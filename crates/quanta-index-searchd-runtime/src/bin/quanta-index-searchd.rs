//! The release daemon process (SEP-21 P08 / S21-09).

use std::{ffi::OsStr, io::stdin, process::ExitCode};

#[path = "process_entry/independent_full_original.rs"]
mod independent_full_original;
mod process_entry;

fn main() -> ExitCode {
    use quanta_index_searchd_runtime::native_product;

    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(OsStr::new("verify-independent-full-original")) {
        if args.next().is_some() {
            eprintln!("verify-independent-full-original accepts an Original pair on stdin");
            return ExitCode::from(2);
        }
        return match independent_full_original::verify(stdin().lock()) {
            Ok(()) => {
                println!("verified");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("error: {error}");
                ExitCode::FAILURE
            }
        };
    }
    process_entry::run_native_process(
        native_product::run_command,
        native_product::run_command_with_capture,
    )
}
