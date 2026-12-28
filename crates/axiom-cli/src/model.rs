//! Optional two-file desktop distribution. Keep the model evaluator in
//! the entry process and load the complete application on demand.
mod common;
mod standalone;
use common::{error, failure};
use std::{
    env,
    io::{self, Write},
    process::{Command, ExitCode, Stdio},
};

fn desktop(args: &[String], structured: bool, source: Option<String>) -> io::Result<ExitCode> {
    // Fixed, co-installed sibling. Never search PATH or the model directory.
    let exe = env::current_exe()?;
    let name = if exe.file_stem().is_some_and(|n| n == "axiom-model") {
        "axiom" // unrenamed Cargo bin pair
    } else {
        "axiom-desktop"
    };
    let engine = exe.with_file_name(format!("{name}{}", env::consts::EXE_SUFFIX));
    if exe == engine {
        return Err(io::Error::other(
            "the desktop executable was replaced by the model launcher",
        ));
    }
    let mut command = Command::new(engine);
    let status = if let Some(text) = source {
        // The file may be a pipe or may have changed since it was read.
        // Pass exactly the original bounded snapshot, even for a failed screen.
        command.arg(&args[0]).arg("--stdin").args(&args[2..]);
        if structured {
            command.arg("--json");
        }
        let mut child = command.stdin(Stdio::piped()).spawn()?;
        let write = child.stdin.take().unwrap().write_all(text.as_bytes());
        let status = child.wait()?;
        write?;
        status
    } else {
        command.args(env::args_os().skip(1));
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            return Err(command.exec());
        }
        #[cfg(not(unix))]
        command.status()?
    };
    Ok(ExitCode::from(
        status
            .code()
            .and_then(|c| u8::try_from(c).ok())
            .unwrap_or(1),
    ))
}

fn main() -> ExitCode {
    let mut args: Vec<_> = env::args().skip(1).collect();
    let structured = args.iter().any(|s| s == "--json");
    args.retain(|s| s != "--json");
    if args == ["--version"] {
        let version = env!("CARGO_PKG_VERSION");
        if structured {
            println!("{}", serde_json::json!({"version":version}));
        } else {
            println!("{version}");
        }
        return ExitCode::SUCCESS;
    }
    let mut parsed = None;
    match standalone::request(&args, structured, true, &mut parsed) {
        Ok(Some(text)) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Ok(None) => desktop(&args, structured, parsed.map(|(text, _)| text)).unwrap_or_else(|e| {
            failure(
                error(
                    "DESKTOP",
                    format!("could not run the co-installed axiom-desktop: {e}"),
                ),
                structured,
            )
        }),
        Err(e) => failure(e, structured),
    }
}
