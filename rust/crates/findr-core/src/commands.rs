//! Commands offered among the results, such as "Recycle Bin".

use crate::{query, text};

/// Targets the launcher handles itself. Windows opens all others.
pub const SETTINGS: &str = "glide:settings";
pub const EXIT: &str = "glide:exit";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Command {
    pub title: String,
    pub target: String,
    pub keywords: &'static [&'static str],
    pub arguments: String,
}

pub fn built_in() -> Vec<Command> {
    let command = |title: &str, target: &str, keywords| Command {
        title: title.to_owned(),
        target: target.to_owned(),
        keywords,
        arguments: String::new(),
    };

    vec![
        command("Glide Options", SETTINGS, &["settings", "preferences", "config"]),
        command("Exit Glide", EXIT, &["quit", "close"]),
        command("Recycle Bin", "shell:RecycleBinFolder", &["trash"]),
        command("Windows Settings", "ms-settings:", &["system", "preferences"]),
        command("Control Panel", "control.exe", &[]),
        command("This PC", "shell:MyComputerFolder", &["computer", "drives"]),
        command("Downloads", "shell:Downloads", &[]),
        command("Startup Folder", "shell:Startup", &["autostart"]),
    ]
}

/// The commands with a word that starts with each term. Only the starts of
/// words count, which keeps commands out of ordinary searches for files.
pub fn matching<'a>(query: &str, commands: &'a [Command]) -> Vec<&'a Command> {
    let terms: Vec<Vec<u16>> = query::parse(query).iter().map(|term| term.encode_utf16().collect()).collect();

    if terms.is_empty() {
        return Vec::new();
    }

    commands
        .iter()
        .filter(|command| {
            let words: Vec<Vec<u16>> = command
                .title
                .split(' ')
                .chain(command.keywords.iter().copied())
                .map(|word| word.encode_utf16().collect())
                .collect();

            terms.iter().all(|term| words.iter().any(|word| text::starts_with_ignore_case(word, term)))
        })
        .collect()
}
