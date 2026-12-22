//! `signalman`: see the library for what it does and `signalman help` for how to use it.
use serde_json::Value;
use signalman::{parse, resolve, watch_topics, CallError, Client, Command, Options, USAGE};
use std::io::Write;
use std::process::ExitCode;

fn show(v: &Value, options: &Options) -> String {
    if options.compact {
        v.to_string()
    } else {
        serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string())
    }
}

/// Prints one line. `false` when the reader of the output has gone (a closed pipe, as in
/// `signalman watch | head`), which is the end of the job and not an error.
fn print_line(text: &str) -> bool {
    writeln!(std::io::stdout(), "{text}").is_ok()
}

fn fail(e: &CallError) -> ExitCode {
    eprintln!("signalman: {e}");
    match e {
        CallError::Rpc(_) => ExitCode::from(1),
        CallError::Connection(_) => ExitCode::from(2),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (options, command) = match parse(&args) {
        Ok(parsed) => parsed,
        Err(e) => {
            eprintln!("signalman: {e}");
            return ExitCode::from(2);
        }
    };
    if command == Command::Help {
        print_line(USAGE);
        return ExitCode::SUCCESS;
    }
    let info = match resolve(&options) {
        Ok(info) => info,
        Err(e) => {
            eprintln!("signalman: {e}");
            return ExitCode::from(2);
        }
    };
    let mut client = match Client::connect(&info) {
        Ok(client) => client,
        Err(e) => return fail(&e),
    };
    match command {
        Command::Call { method, params } => match client.call(&method, params) {
            Ok(result) => {
                print_line(&show(&result, &options));
                ExitCode::SUCCESS
            }
            Err(e) => fail(&e),
        },
        Command::Watch(given) => {
            let topics = watch_topics(&given);
            if let Err(e) = client.call("events.subscribe", serde_json::json!({"topics": topics})) {
                return fail(&e);
            }
            loop {
                match client.next_event() {
                    Ok((topic, data)) => {
                        let line = serde_json::json!({"event": topic, "data": data});
                        if !print_line(&line.to_string()) {
                            return ExitCode::SUCCESS;
                        }
                    }
                    // The app closed the connection (or this was stopped): nothing more to say.
                    Err(e) => return fail(&e),
                }
            }
        }
        Command::Help => ExitCode::SUCCESS,
    }
}
