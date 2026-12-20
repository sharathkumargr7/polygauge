mod cli;
mod config;
mod json;
mod presets;
mod profiler;
mod runner;
mod server;

use std::env;
use std::process;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();

    if args.is_empty() {
        if let Err(e) = server::serve("127.0.0.1", 8787) {
            eprintln!("Error: {}", e);
            process::exit(1);
        }
        return;
    }

    match args[0].as_str() {
        "serve" => {
            let mut host = "127.0.0.1".to_string();
            let mut port: u16 = 8787;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--host" => {
                        i += 1;
                        if let Some(h) = args.get(i) {
                            host = h.clone();
                        }
                    }
                    "--port" | "-p" => {
                        i += 1;
                        if let Some(p) = args.get(i) {
                            match p.parse::<u16>() {
                                Ok(v) => port = v,
                                Err(_) => {
                                    eprintln!("Invalid port '{}'", p);
                                    process::exit(1);
                                }
                            }
                        }
                    }
                    other => {
                        eprintln!("Unknown serve option '{}'", other);
                        process::exit(1);
                    }
                }
                i += 1;
            }
            if let Err(e) = server::serve(&host, port) {
                eprintln!("Error: {}", e);
                process::exit(1);
            }
        }
        "run" => {
            let code = cli::cmd_run(&args[1..]);
            process::exit(code);
        }
        "suite" => {
            let code = cli::cmd_suite(&args[1..]);
            process::exit(code);
        }
        "langs" | "languages" => {
            cli::cmd_langs();
        }
        "help" | "--help" | "-h" => {
            cli::print_help();
        }
        other => {
            eprintln!("Unknown subcommand '{}'\n", other);
            cli::print_help();
            process::exit(1);
        }
    }
}
