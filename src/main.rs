use std::{env, fs, process::ExitCode};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if matches!(args.as_slice(), [arg] if arg == "--help" || arg == "-h") {
        println!("RustViews {}\nUsage: rustviews expand|run|tidy <program.prg>\n       rustviews ui [folder]\n       rustviews --licenses",env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if matches!(args.as_slice(), [arg] if arg == "--version" || arg == "-V") {
        println!("rustviews {}",env!("CARGO_PKG_VERSION"));return ExitCode::SUCCESS;
    }
    if matches!(args.as_slice(), [arg] if arg == "--licenses") {
        print!("{}\n{}", include_str!("../THIRD_PARTY_STATS.md"),include_str!("../THIRD_PARTY_DEPENDENCIES.md"));
        return ExitCode::SUCCESS;
    }
    if args.first().is_some_and(|command| command == "ui") {
        return ui(args.get(1).map_or(".", String::as_str));
    }
    let [command, path] = args.as_slice() else {
        eprintln!("usage: rustviews expand|run|tidy <program.prg>  or  rustviews ui [folder]");
        return ExitCode::FAILURE;
    };
    if !["expand", "run", "tidy"].contains(&command.as_str()) {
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
        Ok(lines) if command == "expand" => {
            lines.iter().for_each(|line| println!("{line}"));
            ExitCode::SUCCESS
        }
        Ok(lines) if command == "tidy" => match rustviews::translate(&lines) {
            Ok(script) => {
                print!("{script}");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("{path}: {error}");
                ExitCode::FAILURE
            }
        },
        Ok(lines) => match rustviews::execute(&lines, &folder) {
            Ok(csv) => {
                print!("{csv}");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("{path}: {error}");
                ExitCode::FAILURE
            }
        },
        Err(error) => {
            eprintln!("{path}: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Open the interface for the programs and data in `folder`.
fn ui(folder: &str) -> ExitCode {
    let folder = match std::path::absolute(folder) {
        Ok(full) => full.join("").display().to_string(),
        Err(error) => {
            eprintln!("{folder}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let port = env::var("PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(8731);
    match rustviews::serve(&folder, port) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("cannot open port {port}: {error}");
            ExitCode::FAILURE
        }
    }
}
