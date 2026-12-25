//! The index service: reads the MFT and the change journal of every fixed NTFS
//! volume and keeps the index files that searches read. Windows runs it as
//! `--service`; the other commands register it or run it by hand.

pub mod log;
pub mod schedule;
pub mod stop;
pub mod volume;
pub mod worker;

mod host;
mod installer;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use glide_core::folders;
use windows::Win32::System::Console::{CTRL_BREAK_EVENT, CTRL_C_EVENT, SetConsoleCtrlHandler};
use windows::core::BOOL;

use crate::log::Log;
use crate::stop::Stop;
use crate::volume::Volume;

pub const USAGE: &str = "\
Index service, from an elevated prompt:
  --service-install         register the index service and start it; moves an existing one to this program
  --service-uninstall       stop and remove the index service; the index files stay
  --service-build [folder]  make the indexes once, in another folder if one is given
  --service-console         run the service in this window";

/// Runs the service command in `args`, or returns nothing when there is none.
pub fn run(args: &[String]) -> Option<ExitCode> {
    let command = args.first()?.as_str();

    if !command.starts_with("--service") {
        return None;
    }

    let Some(folder) = folders::index_folder() else {
        eprintln!("Windows does not say where program data is kept.");
        return Some(ExitCode::FAILURE);
    };

    Some(match command {
        "--service" => {
            volume::enable_backup_privilege();
            host::run(folder)
        }
        "--service-install" => finish(
            std::env::current_exe()
                .map_err(|error| installer::Refused { code: 1, text: error.to_string() })
                .and_then(|program| installer::install(&program, &folder)),
        ),
        "--service-uninstall" => finish(installer::uninstall()),
        "--service-build" => build_once(&args.get(1).map_or(folder, PathBuf::from)),
        "--service-console" => run_here(&folder),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    })
}

fn finish(done: Result<(), installer::Refused>) -> ExitCode {
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(refused) => {
            eprintln!("{}", refused.text);
            ExitCode::FAILURE
        }
    }
}

fn build_once(folder: &Path) -> ExitCode {
    volume::enable_backup_privilege();

    if let Err(error) = std::fs::create_dir_all(folder) {
        eprintln!("{}: {error}", folder.display());
        return ExitCode::FAILURE;
    }

    let mut code = ExitCode::SUCCESS;

    for letter in volume::fixed_ntfs() {
        match Volume::open(letter).and_then(|volume| worker::build(&volume, letter, folder, &Stop::new())) {
            Ok(built) => println!("{letter}: {} entries from {} records", built.entries, built.records),
            Err(error) => {
                eprintln!("{letter}: {error}");
                code = ExitCode::from(2);
            }
        }
    }

    code
}

fn run_here(folder: &Path) -> ExitCode {
    static STOP: Stop = Stop::new();

    extern "system" fn on_control(event: u32) -> BOOL {
        let is_stop = matches!(event, CTRL_C_EVENT | CTRL_BREAK_EVENT);

        if is_stop {
            STOP.request();
        }

        is_stop.into()
    }

    volume::enable_backup_privilege();
    // SAFETY: the handler stays where it is for as long as the process runs.
    let _ = unsafe { SetConsoleCtrlHandler(Some(on_control), true) };

    match worker::run(&volume::fixed_ntfs(), folder, &Log::new(folder), &STOP) {
        Ok(()) if STOP.is_requested() => ExitCode::SUCCESS,
        Ok(()) => {
            eprintln!("No volume could be opened. Run this from an elevated prompt.");
            ExitCode::FAILURE
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
