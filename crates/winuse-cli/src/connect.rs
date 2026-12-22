//! `deskuse connect`: DeskUse in the configuration of the AI clients on this PC.

use std::path::Path;

use anyhow::{bail, Context, Result};
use winuse_mcp::clients::{found, Client, Found, Places, Start, State};

pub fn run(names: &[String], all: bool, remove: bool, config: Option<&Path>) -> Result<()> {
    let places =
        Places::of_this_person().context("Windows does not tell where your folders are")?;
    let start = Start::this_program(config)?;
    let here = found(&places, &start);
    if names.is_empty() && !all {
        list(&here);
        return Ok(());
    }
    let mut chosen = Vec::new();
    for name in names {
        let Some(client) = Client::by_id(name) else {
            let known: Vec<_> = Client::ids().collect();
            bail!(
                "there is no client '{name}'. Known are: {}",
                known.join(", ")
            );
        };
        chosen.push(client);
    }
    if all {
        chosen.extend(here.iter().filter_map(|client| Client::by_id(client.id)));
    }
    let mut failed = 0;
    for client in chosen {
        let done = match remove {
            true => client.disconnect(&places, &start),
            false => client.connect(&places, &start),
        };
        match (done, remove) {
            (Ok(()), true) => println!("{}: DeskUse is not in it any more.", client.name),
            (Ok(()), false) => {
                println!(
                    "{}: added. Start it again, and it has the tool 'deskuse'.",
                    client.name
                );
            }
            (Err(why), _) => {
                failed += 1;
                eprintln!("{}: {why:#}", client.name);
            }
        }
    }
    match failed {
        0 => Ok(()),
        _ => bail!("{failed} of them did not work"),
    }
}

fn list(here: &[Found]) {
    if here.is_empty() {
        println!("No AI client that DeskUse knows was found on this PC.");
        println!("Any other one can start: deskuse.exe serve --stdio");
        return;
    }
    println!("AI clients on this PC:");
    println!();
    for client in here {
        let state = match &client.state {
            State::NotAdded => "DeskUse is not in it".to_string(),
            State::Added => "has DeskUse".to_string(),
            State::Other { command } => format!("starts another one: {command}"),
            State::Unreadable { why } => format!("its file cannot be read: {why}"),
        };
        println!("  {:<16} {:<26} {state}", client.id, client.name);
    }
    println!();
    println!("Add it:       deskuse connect <name> ...   or  deskuse connect --all");
    println!("Take it out:  deskuse connect --remove <name> ...");
}
