//! `mesh` binary entry point. All behaviour lives in the library.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let config = mesh_runtime::Config::from_env();
    match mesh_cli::execute(&config, &args) {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("error: {}", error.message);
            ExitCode::from(u8::try_from(error.exit_code).unwrap_or(1))
        }
    }
}
