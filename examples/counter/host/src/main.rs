//! counter-host: a tiny host with long-lived state (the count) and a hot worker for text.
//! State lives here; the worker only turns (count, args) into text. Edit the worker, offer a
//! new generation with `hbuild watch --once --app examples/counter`, and the next `value`
//! answers from the new worker in the same process.

use std::io::{BufRead, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use hbuild_core::receiver::{spawn_poller, Event, Receiver};
use hbuild_json::JsonWorker;
use serde_json::{json, Value};

const APP: &str = "counter";

fn main() {
    let receiver = Arc::new(Mutex::new(Receiver::open(APP)));
    spawn_poller(Arc::clone(&receiver), Duration::from_millis(250), |event| {
        match event {
            Event::Swapped { generation, sha256 } => {
                println!("\n[gen {generation}] swapped {}\n", short(&sha256));
            }
            Event::RolledBack { generation, sha256 } => {
                println!("\n[gen {generation}] rolled back to {}\n", short(&sha256));
            }
            Event::Rejected { reason } => println!("\n[rejected] {reason}\n"),
        }
        let _ = std::io::stdout().flush();
    });

    println!("counter-host: count lives in this host; text comes from the hot worker.");
    println!("commands: inc | dec | value | greet <name> | quit");

    let mut count: i64 = 0;
    let stdin = std::io::stdin();
    let mut line = String::new();
    loop {
        line.clear();
        let Ok(read) = stdin.lock().read_line(&mut line) else {
            break;
        };
        if read == 0 {
            break;
        }
        let mut parts = line.split_whitespace();
        let Some(command) = parts.next() else {
            continue;
        };
        match command {
            "quit" | "exit" => break,
            "inc" => {
                count += 1;
                println!("count = {count}");
            }
            "dec" => {
                count -= 1;
                println!("count = {count}");
            }
            "value" | "greet" => {
                let guard = receiver.lock().unwrap();
                let Some(reloader) = guard.reloader() else {
                    println!("(no generation loaded yet: run `hbuild watch --once --app examples/counter`)");
                    continue;
                };
                let worker = JsonWorker::new(reloader);
                let (method, body): (&str, Value) = if command == "value" {
                    ("value", json!({ "count": count }))
                } else {
                    (
                        "greet",
                        json!({ "count": count, "name": parts.next().unwrap_or("friend") }),
                    )
                };
                match worker.call(method, &body) {
                    Ok(value) => println!(
                        "gen {}: {}",
                        guard.generation(),
                        value
                            .get("text")
                            .and_then(|text| text.as_str())
                            .map(str::to_string)
                            .unwrap_or_else(|| value.to_string())
                    ),
                    Err(error) => println!("worker error: {error}"),
                }
            }
            other => println!("unknown command `{other}`"),
        }
    }
}

fn short(sha256: &str) -> &str {
    &sha256[..sha256.len().min(8)]
}
