//! `electura-mcp`: Electura for outside agents, over the Model Context Protocol.
//!
//! A program that works with a language model starts this server with the project file it may work
//! on, and talks to it over standard input and output. The tools are those of the built-in
//! assistant, plus the ones that belong to a file: open, list the changes, save. The server reads and
//! writes that one file only, writes it only when told to, and has nothing in it that could reach the
//! network.
//!
//! | Module | Does |
//! |---|---|
//! | [`protocol`] | messages in and out, both ways to begin a conversation, stopping a call |
//! | [`tools`] | the list of tools, and carrying them out |
//! | [`draft`] | the project file, and the versions of it being worked on |
//! | [`schema`] | arguments against the schema of a tool |

mod draft;
mod protocol;
mod schema;
mod tools;

use draft::ProjectFile;
use std::process::ExitCode;
use std::sync::OnceLock;
use std::time::Instant;

const USAGE: &str = "Electura for outside agents: a Model Context Protocol server over standard input and output

Usage:
  electura-mcp <project.electura>

The program that uses the server starts it, with the one project it may work on. The file changes only
when that program calls save_project. No other file is read or written, and nothing goes to the network.";

fn now_ms() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--help" | "-h"] => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        ["--version"] => {
            println!("electura-mcp {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        [path] if !path.starts_with('-') => path,
        _ => {
            eprintln!("electura-mcp: give the project file to work on, and nothing else.\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    // A wrong file name is told at once, to whoever set the server up, not to the model later on.
    let file = match ProjectFile::at(path).and_then(|f| f.read().map(|_| f)) {
        Ok(file) => file,
        Err(e) => {
            eprintln!("electura-mcp: {e}");
            return ExitCode::from(2);
        }
    };
    electura_api::set_clock(now_ms);
    protocol::serve(file);
    ExitCode::SUCCESS
}
