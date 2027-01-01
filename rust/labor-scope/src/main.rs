use std::process::ExitCode;

fn main() -> ExitCode {
    match labor_scope::cli::run() {
        Ok(()) => ExitCode::SUCCESS,
        // Whoever read the output has seen enough.
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(e) => {
            anstream::eprintln!("{0}{e}{0:#}", labor_scope::cli::RED);
            ExitCode::FAILURE
        }
    }
}
