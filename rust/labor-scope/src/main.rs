use std::process::ExitCode;

fn main() -> ExitCode {
    match labor_scope::cli::run() {
        Ok(()) => ExitCode::SUCCESS,
        // Whoever read the output has seen enough. A Scope that is unplugged gives the same kind on Linux and
        // a Mac, but without a number of the system.
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe && e.raw_os_error().is_some() => {
            ExitCode::SUCCESS
        }
        Err(e) => {
            anstream::eprintln!("{0}{e}{0:#}", labor_scope::cli::RED);
            ExitCode::FAILURE
        }
    }
}
