//! Registers the service with `sc.exe`, which explains in words what is wrong
//! when it is not elevated or the service is in a state that is in the way.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

const NAME: &str = "FindrIndex";
const DISPLAY_NAME: &str = "Findr Index";

const ALREADY_EXISTS: i32 = 1073;
const NOT_RUNNING: i32 = 1062;

/// What `sc.exe` said, with its exit code.
pub struct Refused {
    pub code: i32,
    pub text: String,
}

type Result<T> = std::result::Result<T, Refused>;

/// Registers this program as the service and starts it. A service that exists,
/// from an older install or another folder, is stopped and moved here.
pub fn install(program: &Path, folder: &Path) -> Result<()> {
    let command = format!("\"{}\" --service", program.display());
    let settings = ["binPath=", &command, "start=", "auto", "DisplayName=", DISPLAY_NAME];

    match sc(&[&["create", NAME], &settings[..]].concat()) {
        Err(refused) if refused.code == ALREADY_EXISTS => {
            stop()?;
            sc(&[&["config", NAME], &settings[..]].concat())?;
            println!("Moved the existing {DISPLAY_NAME} service to {}.", program.display());
        }
        created => _ = created?,
    }

    restart_on_failure();

    if let Err(refused) = sc(&["start", NAME]) {
        eprintln!("The service is registered but did not start.");
        eprintln!("Log: {}", folder.join("service.log").display());
        return Err(refused);
    }

    println!("{DISPLAY_NAME} ({NAME}) runs {command} and is started.");
    println!("Index directory: {}", folder.display());
    Ok(())
}

pub fn uninstall() -> Result<()> {
    // Only the removal has to succeed.
    let _ = stop();
    sc(&["delete", NAME])?;

    println!("Removed {DISPLAY_NAME} ({NAME}).");
    println!("Index files were left in place; delete them by hand if you want them gone.");
    Ok(())
}

/// Without this a service that dies stays down until Windows starts again,
/// and the index goes stale unnoticed. The flag counts an exit with an error
/// as a failure too, not only a crash.
fn restart_on_failure() {
    let actions = "restart/5000/restart/30000/restart/120000";
    let set = sc(&["failure", NAME, "reset=", "86400", "actions=", actions])
        .and_then(|_| sc(&["failureflag", NAME, "1"]));

    if let Err(refused) = set {
        eprintln!("Could not have the service restarted on failure: {}", refused.text);
    }
}

fn stop() -> Result<()> {
    match sc(&["stop", NAME]) {
        Err(refused) if refused.code != NOT_RUNNING => return Err(refused),
        _ => {}
    }

    for _ in 0..40 {
        if sc(&["query", NAME]).map_or(true, |state| state.contains("STOPPED")) {
            break;
        }

        std::thread::sleep(Duration::from_millis(250));
    }

    Ok(())
}

fn sc(arguments: &[&str]) -> Result<String> {
    let output = Command::new("sc.exe")
        .args(arguments)
        .output()
        .map_err(|error| Refused { code: 1, text: format!("sc.exe did not start: {error}") })?;
    let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();

    match output.status.code() {
        Some(0) => Ok(text),
        code => Err(Refused { code: code.unwrap_or(1), text }),
    }
}
