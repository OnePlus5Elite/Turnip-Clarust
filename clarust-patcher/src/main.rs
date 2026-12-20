use std::process::ExitCode;

#[path = "patcher.rs"]
mod patcher;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if patcher::run(&args) {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(2)
    }
}
