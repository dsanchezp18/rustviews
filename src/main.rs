use std::{env, fs, process::ExitCode};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let [command, path] = args.as_slice() else {
        eprintln!("usage: rustviews expand <program.prg>");
        return ExitCode::FAILURE;
    };
    if command != "expand" {
        eprintln!("unknown command: {command}");
        return ExitCode::FAILURE;
    }

    // older programs are often not valid UTF-8, so read bytes and convert
    let source = match fs::read(path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(error) => {
            eprintln!("{path}: {error}");
            return ExitCode::FAILURE;
        }
    };

    let folder = std::path::absolute(path)
        .ok()
        .and_then(|full| full.parent().map(|parent| parent.join("")))
        .map_or_else(String::new, |folder| folder.display().to_string());

    match rustviews::expand(&source, &folder) {
        Ok(lines) => {
            lines.iter().for_each(|line| println!("{line}"));
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{path}: {error}");
            ExitCode::FAILURE
        }
    }
}
