//! `deskuse connect`: DeskUse in the configuration of the AI clients on this PC.

use std::path::Path;

use anyhow::{bail, Context, Result};
use winuse_mcp::clients::{found, Client, Found, Places, Problem, Start, State, TEMPORARY};

pub fn run(names: &[String], all: bool, remove: bool, config: Option<&Path>) -> Result<()> {
    let places =
        Places::of_this_person().context("Windows does not tell where your folders are")?;
    let start = Start::this_program(config)?;
    if names.is_empty() && !all {
        list(&found(&places, &start), start.temporary);
        return Ok(());
    }
    if start.temporary && !remove {
        bail!(TEMPORARY);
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
        let here = found(&places, &start);
        chosen.extend(here.iter().filter_map(|client| Client::by_id(client.id)));
    }
    let mut failed = 0;
    for client in chosen {
        match change(client, &places, &start, all, remove) {
            Ok(done) => println!("{}: {done}", client.name),
            Err(why) => {
                failed += 1;
                eprintln!("{}: {why}", client.name);
            }
        }
    }
    match failed {
        0 => Ok(()),
        _ => bail!("{failed} of them did not work"),
    }
}

/// Change one client, and say in a line what was done or why not. With `all` nobody has named
/// it, so an entry that is something else than DeskUse on this PC is not touched.
fn change(
    client: &Client,
    places: &Places,
    start: &Start,
    all: bool,
    remove: bool,
) -> Result<String, String> {
    if let (true, State::Other { command }) = (all, client.state(places, start)) {
        let (what, option) = match remove {
            true => ("take it out", "--remove "),
            false => ("replace it", ""),
        };
        return Ok(format!(
            "left alone, its entry 'deskuse' is something else: {command}. To {what}: deskuse connect {option}{}",
            client.id
        ));
    }
    let other_settings = client.has_other_settings(places, start);
    let done = match remove {
        true => client.disconnect(places, start),
        false => client.connect(places, start),
    };
    match (done, remove) {
        (Ok(State::NotAdded), true) => Ok("DeskUse was not in it.".into()),
        (Ok(_), true) => Ok("DeskUse is not in it any more.".into()),
        (Ok(State::Added), false) if other_settings => Ok(
            "starts DeskUse with this configuration file now. Its other options stay. Start it again."
                .into(),
        ),
        (Ok(State::Added), false) => Ok("has DeskUse already.".into()),
        (Ok(State::Moved { command }), false) => Ok(format!(
            "its entry starts this deskuse.exe with 'serve --stdio' now. It was: {command}. Its other options stay. Start it again."
        )),
        (Ok(State::Other { command }), false) => Ok(format!(
            "added in place of {command}. Start it again, and it has the tool 'deskuse'."
        )),
        (Ok(_), false) => {
            Ok("added. Start it again, and it has the tool 'deskuse'.".into())
        }
        (Err(why), _) => Err(match why.problem {
            Problem::ByHand if remove => format!("{}. Take the entry out by hand.", why.detail),
            Problem::ByHand => format!("{}. Add the entry by hand.", why.detail),
            Problem::ClientRefused => format!("its own command did not do it: {}", why.detail),
            _ => why.detail,
        }),
    }
}

fn list(here: &[Found], temporary: bool) {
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
            State::Added if client.other_settings => {
                "has DeskUse, but not with this configuration file".to_string()
            }
            State::Added => "has DeskUse".to_string(),
            State::Moved { command } => format!("its entry is out of date: {command}"),
            State::Other { command } => format!("its entry 'deskuse' is something else: {command}"),
            State::Unreadable { why } => format!("its file cannot be read: {why}"),
        };
        println!("  {:<16} {:<26} {state}", client.id, client.name);
    }
    println!();
    if temporary {
        println!("{TEMPORARY}");
        return;
    }
    println!("Add it:       deskuse connect <name> ...   or  deskuse connect --all");
    println!("Take it out:  deskuse connect --remove <name> ...");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `--all` is said without a look at what is there. So it adds and moves DeskUse, and an
    /// entry that is something else needs its client named.
    #[test]
    fn all_clients_at_once_never_loses_an_entry_that_is_something_else() {
        let id = format!("deskuse-connect-{}", std::process::id());
        let home = std::env::temp_dir().join(id);
        let places = Places {
            roaming: home.join("roaming"),
            local: home.join("local"),
            home: home.clone(),
            ..Places::default()
        };
        let start = Start {
            command: r"C:\Tools\deskuse\deskuse.exe".into(),
            args: vec!["serve".into(), "--stdio".into()],
            temporary: false,
        };
        let cursor = Client::by_id("cursor").unwrap();
        let file = home.join(r".cursor\mcp.json");
        std::fs::create_dir_all(home.join(".cursor")).unwrap();
        let has = |entry: &str| {
            let text = format!(r#"{{"mcpServers": {{"deskuse": {entry}}}}}"#);
            std::fs::write(&file, &text).unwrap();
            text
        };
        let run = |all, remove| change(cursor, &places, &start, all, remove);

        let theirs = has(r#"{"url": "https://pc.example/mcp"}"#);
        for (remove, how) in [(false, "deskuse connect cursor"), (true, "--remove cursor")] {
            let said = run(true, remove).unwrap();
            assert!(said.starts_with("left alone"), "{said}");
            assert!(said.contains("https://pc.example/mcp"), "{said}");
            assert!(said.ends_with(how), "{said}");
            assert_eq!(std::fs::read_to_string(&file).unwrap(), theirs);
        }
        let said = run(false, false).unwrap();
        assert!(
            said.contains("in place of https://pc.example/mcp"),
            "{said}"
        );
        assert_eq!(run(true, false).unwrap(), "has DeskUse already.");

        has(r#"{"command": "D:\\old\\deskuse.exe", "args": ["serve", "--stdio"]}"#);
        let said = run(true, false).unwrap();
        assert!(said.contains(r"It was: D:\old\deskuse.exe."), "{said}");
        let mut strict = start.clone();
        strict
            .args
            .extend(["--config".into(), r"D:\strict.json".into()]);
        let said = change(cursor, &places, &strict, true, false).unwrap();
        assert!(said.contains("this configuration file"), "{said}");
        let said = change(cursor, &places, &strict, true, false).unwrap();
        assert_eq!(said, "has DeskUse already.");
        assert!(run(true, true).unwrap().contains("not in it any more"));
        assert_eq!(run(true, true).unwrap(), "DeskUse was not in it.");

        std::fs::write(&file, "{ // mine\n}").unwrap();
        let said = run(true, false).unwrap_err();
        assert!(said.ends_with("Add the entry by hand."), "{said}");
        assert_eq!(said.lines().count(), 1, "{said}");
        let _ = std::fs::remove_dir_all(&home);
    }
}
