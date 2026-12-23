//! Runs the index service under Windows' service control manager.

use std::ffi::c_void;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicPtr, Ordering};

use windows::Win32::Foundation::{ERROR_SERVICE_SPECIFIC_ERROR, NO_ERROR, WIN32_ERROR};
use windows::Win32::System::Services::{
    RegisterServiceCtrlHandlerExW, SERVICE_ACCEPT_SHUTDOWN, SERVICE_ACCEPT_STOP, SERVICE_CONTROL_SHUTDOWN,
    SERVICE_CONTROL_STOP, SERVICE_RUNNING, SERVICE_STATUS, SERVICE_STATUS_CURRENT_STATE,
    SERVICE_STATUS_HANDLE, SERVICE_STOP_PENDING, SERVICE_STOPPED, SERVICE_TABLE_ENTRYW,
    SERVICE_WIN32_OWN_PROCESS, SetServiceStatus, StartServiceCtrlDispatcherW,
};
use windows::core::{PWSTR, w};

use crate::log::Log;
use crate::stop::Stop;
use crate::{volume, worker};

static STOP: Stop = Stop::new();
static FOLDER: OnceLock<PathBuf> = OnceLock::new();
static STATUS: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

/// Serves until Windows stops the service. Only the control manager can start
/// it this way.
pub fn run(folder: PathBuf) -> ExitCode {
    let _ = FOLDER.set(folder);

    let table = [
        SERVICE_TABLE_ENTRYW {
            lpServiceName: PWSTR(w!("GlideIndex").as_ptr().cast_mut()),
            lpServiceProc: Some(service_main),
        },
        SERVICE_TABLE_ENTRYW::default(),
    ];

    // SAFETY: the table ends with an empty entry and lives until the service
    // has ended. The name is only read.
    match unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) } {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Only Windows can start the service this way: {error}");
            eprintln!("Use --service-install, or --service-console to run it in this window.");
            ExitCode::FAILURE
        }
    }
}

extern "system" fn service_main(_: u32, _: *mut PWSTR) {
    // SAFETY: the handler stays where it is for as long as the process runs.
    let Ok(status) = (unsafe { RegisterServiceCtrlHandlerExW(w!("GlideIndex"), Some(control), None) }) else {
        return;
    };

    STATUS.store(status.0, Ordering::Release);
    report(SERVICE_RUNNING, NO_ERROR);

    let folder = FOLDER.get().expect("set before the service starts");
    let log = Log::new(folder);
    log_panics(&log);

    if let Err(error) = worker::run(&volume::fixed_ntfs(), folder, &log, &STOP) {
        log.write(format!("the indexer failed: {error}"));
    }

    // Unless it was asked to stop, the worker returns only when something is
    // wrong. Said as an error, so that Windows starts the service again.
    if STOP.is_requested() {
        report(SERVICE_STOPPED, NO_ERROR);
    } else {
        log.write("the indexer stopped on its own; reporting a failure so the service is restarted");
        report(SERVICE_STOPPED, ERROR_SERVICE_SPECIFIC_ERROR);
    }
}

extern "system" fn control(control: u32, _: u32, _: *mut c_void, _: *mut c_void) -> u32 {
    if matches!(control, SERVICE_CONTROL_STOP | SERVICE_CONTROL_SHUTDOWN) {
        report(SERVICE_STOP_PENDING, NO_ERROR);
        STOP.request();
    }

    NO_ERROR.0
}

/// A panic ends the process, and Windows starts the service again; without
/// this nobody would know why.
fn log_panics(log: &Log) {
    let log = log.clone();
    std::panic::set_hook(Box::new(move |panic| log.write(format!("the indexer crashed: {panic}"))));
}

fn report(state: SERVICE_STATUS_CURRENT_STATE, exit_code: WIN32_ERROR) {
    let status = SERVICE_STATUS {
        dwServiceType: SERVICE_WIN32_OWN_PROCESS,
        dwCurrentState: state,
        dwControlsAccepted: SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN,
        dwWin32ExitCode: exit_code.0,
        dwServiceSpecificExitCode: u32::from(exit_code == ERROR_SERVICE_SPECIFIC_ERROR),
        dwCheckPoint: 0,
        dwWaitHint: 10_000,
    };

    // SAFETY: the handle came from the registration and is never closed.
    let _ = unsafe { SetServiceStatus(SERVICE_STATUS_HANDLE(STATUS.load(Ordering::Acquire)), &status) };
}
