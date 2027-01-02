//! Puts the skill for coding agents where they look for it. The skill comes with the program, so that
//! both fit together, and nothing is downloaded.

use std::fs;
use std::path::{Path, PathBuf};

use crate::Outcome;
use crate::args::{Agent, SkillOptions};
use crate::files::is_there;
use crate::output::print;
use crate::text::to_line;

const NAME: &str = "package-scanner-cli";
const FILES: [(&str, &str); 2] = [
    (
        "SKILL.md",
        include_str!("../skills/package-scanner-cli/SKILL.md"),
    ),
    (
        "reference.md",
        include_str!("../skills/package-scanner-cli/reference.md"),
    ),
];

impl Agent {
    /// Claude Code has a folder of its own. Most others, such as Codex, Cursor and Copilot, share one.
    fn folder(self) -> &'static str {
        match self {
            Agent::Claude => ".claude/skills",
            Agent::Others => ".agents/skills",
        }
    }
}

pub fn install(options: &SkillOptions) -> Result<Outcome, String> {
    let base = if options.global {
        std::env::home_dir()
            .filter(|path| path.is_absolute())
            .ok_or("The home directory is not known")?
    } else {
        PathBuf::from(".")
    };
    let agents = match options.agent {
        Some(agent) => vec![agent],
        None => vec![Agent::Claude, Agent::Others],
    };
    let folders: Vec<_> = agents
        .iter()
        .map(|agent| base.join(agent.folder()).join(NAME))
        .collect();
    // All of them are checked first, so that a refusal leaves nothing half done.
    for folder in &folders {
        // Somebody who links a folder in their own home knows where it leads. A project can come
        // from anybody.
        if !options.global {
            refuse_way_out(&base, folder)?;
        }
        refuse_other_skill(folder)?;
    }

    let mut output = String::new();
    for folder in &folders {
        let state = write(folder)?;
        let folder = folder.strip_prefix(".").unwrap_or(folder);
        output += &format!("{state}: {}\n", to_line(&folder.display().to_string()));
    }
    print(&output)?;
    Ok(Outcome::Passed)
}

/// A link in the project must not lead to a file outside of it.
fn refuse_way_out(base: &Path, folder: &Path) -> Result<(), String> {
    let describe = |error| format!("Could not read {}: {error}", folder.display());
    let base = fs::canonicalize(base).map_err(describe)?;
    let nearest = folder
        .ancestors()
        .find(|path| is_there(path))
        .unwrap_or(folder);
    if !fs::canonicalize(nearest)
        .map_err(describe)?
        .starts_with(base)
    {
        return Err(format!(
            "Refusing to write to {}, which leads out of this directory",
            folder.display()
        ));
    }
    Ok(())
}

fn refuse_other_skill(folder: &Path) -> Result<(), String> {
    for (name, _) in FILES {
        let path = folder.join(name);
        if is_there(&path) && !fs::symlink_metadata(&path).is_ok_and(|it| it.is_file()) {
            return Err(format!("Not a regular file: {}", path.display()));
        }
    }
    let path = folder.join("SKILL.md");
    if !is_there(&path) {
        return match FILES.iter().find(|(name, _)| is_there(&folder.join(name))) {
            Some((name, _)) => Err(format!(
                "{} belongs to something else, so it was left as it is",
                folder.join(name).display()
            )),
            None => Ok(()),
        };
    }
    let content = fs::read_to_string(&path)
        .map_err(|error| format!("Could not read {}: {error}", path.display()))?;
    if !content
        .lines()
        .any(|line| line.trim_end() == format!("name: {NAME}"))
    {
        return Err(format!(
            "{} is another skill, so it was left as it is",
            path.display()
        ));
    }
    Ok(())
}

fn write(folder: &Path) -> Result<&'static str, String> {
    let describe = |error| format!("Could not write {}: {error}", folder.display());
    let is_new = !is_there(&folder.join("SKILL.md"));
    let is_changed = FILES.iter().any(|(name, content)| {
        fs::read(folder.join(name)).ok().as_deref() != Some(content.as_bytes())
    });
    if !is_changed {
        return Ok("Already up to date");
    }
    fs::create_dir_all(folder).map_err(describe)?;
    for (name, content) in FILES {
        fs::write(folder.join(name), content).map_err(describe)?;
    }
    Ok(if is_new { "Installed" } else { "Updated" })
}
