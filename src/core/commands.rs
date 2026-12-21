//! The command line, opened with `:` like Vim's. Commands have names with
//! a bit of office humour (`layoff` stops every agent) and plain aliases
//! (`stop-all`), so either works and completion finds both.

/// A command as the help and completion show it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    /// What it takes, for the help line.
    pub usage: &'static str,
    pub summary: &'static str,
}

pub const COMMANDS: &[Spec] = &[
    Spec { name: "hire", aliases: &["new"], usage: "[agent] [first message]", summary: "start a new agent session" },
    Spec { name: "fire", aliases: &["stop"], usage: "", summary: "stop the selected agent (its session stays)" },
    Spec { name: "layoff", aliases: &["stop-all"], usage: "", summary: "stop every running agent (sessions stay)" },
    Spec { name: "rehire", aliases: &["reopen", "resume"], usage: "", summary: "bring the selected stopped session back" },
    Spec { name: "standup", aliases: &["status"], usage: "", summary: "what every agent is doing, in one list" },
    Spec { name: "rename", aliases: &["title"], usage: "<title>", summary: "give the selected session another title" },
    Spec { name: "remove", aliases: &["forget"], usage: "", summary: "forget the selected stopped session (its worktree stays)" },
    Spec { name: "edit", aliases: &["e", "nvim"], usage: "[file[:line]]", summary: "open a file in Neovim" },
    Spec { name: "radar", aliases: &["conflicts"], usage: "", summary: "where worktrees change the same code" },
    Spec { name: "diagram", aliases: &["d"], usage: "[kind] [title]", summary: "a new diagram" },
    Spec { name: "label", aliases: &["box"], usage: "<text>", summary: "rename the picked box of the diagram" },
    Spec { name: "ask", aliases: &["revise"], usage: "[request]", summary: "ask an agent to change the open diagram (no request: the bar under it)" },
    Spec { name: "screen", aliases: &["open"], usage: "<name>", summary: "open a screen in the browser" },
    Spec { name: "memo", aliases: &["send", "tell"], usage: "<message>", summary: "send the selected agent a message" },
    Spec { name: "all-hands", aliases: &["broadcast"], usage: "<message>", summary: "send every running agent a message" },
    Spec { name: "handoff", aliases: &[], usage: "<agent>", summary: "continue the selected session with another agent" },
    Spec { name: "restart", aliases: &[], usage: "", summary: "start the selected agent again, same conversation" },
    Spec { name: "model", aliases: &[], usage: "<model>", summary: "the selected agent's model (now, or from its next start)" },
    Spec { name: "access", aliases: &["permission"], usage: "<cli|plan|auto|full>", summary: "what the selected agent may do without asking" },
    Spec { name: "inbox", aliases: &["mail"], usage: "", summary: "questions and approvals agents are waiting on" },
    Spec { name: "history", aliases: &["archive"], usage: "[words]", summary: "past conversations of Claude Code and Codex, to resume" },
    Spec { name: "tasks", aliases: &["backlog"], usage: "", summary: "the workspace's tasks; pick one to start it" },
    Spec { name: "crew", aliases: &["team"], usage: "[name] [message]", summary: "start a crew (a leader and its members)" },
    Spec { name: "worktree", aliases: &["wt", "branch"], usage: "[name | #pr]", summary: "a new worktree (no name: one is made up)" },
    Spec { name: "drop-worktree", aliases: &["wt-rm"], usage: "", summary: "delete the selected worktree (asks first)" },
    Spec { name: "changes", aliases: &["git", "diff"], usage: "", summary: "changed files of the checkout: open, stage, discard" },
    Spec { name: "commit", aliases: &[], usage: "<message>", summary: "commit every change of the checkout" },
    Spec { name: "push", aliases: &[], usage: "", summary: "push the checkout's branch (publishes a new one)" },
    Spec { name: "pull", aliases: &[], usage: "", summary: "pull the checkout's branch" },
    Spec { name: "prs", aliases: &["pulls"], usage: "", summary: "the repository's pull requests" },
    Spec { name: "issues", aliases: &[], usage: "", summary: "the repository's issues; pick one to hand it to an agent" },
    Spec { name: "ci", aliases: &["runs"], usage: "", summary: "the latest CI runs; a failed one can go to an agent" },
    Spec { name: "usage", aliases: &["limits"], usage: "", summary: "how much of the agents' plan limits is used" },
    Spec { name: "ports", aliases: &[], usage: "", summary: "servers listening, by worktree; stop one" },
    Spec { name: "notes", aliases: &["memory"], usage: "", summary: "the workspace's notes for agents, in Neovim" },
    Spec { name: "doctor", aliases: &["checkup"], usage: "", summary: "check the setup: agents, git, gh, Neovim" },
    Spec { name: "settings", aliases: &["config", "prefs"], usage: "", summary: "Cosmo's settings and this TUI's, in Neovim" },
    Spec { name: "shell", aliases: &["sh", "term", "terminal"], usage: "", summary: "a plain terminal in the checkout, listed after the agents" },
    Spec { name: "automations", aliases: &["cron", "schedules"], usage: "", summary: "scheduled agent runs: run now, pause, past runs, delete" },
    Spec { name: "automate", aliases: &["schedule"], usage: "<hourly|daily|weekdays|weekly|\"cron\"> [HH:MM] [day] <prompt>", summary: "a new scheduled run of the default agent here" },
    Spec { name: "mcp", aliases: &[], usage: "[add <command or url>]", summary: "MCP servers agents get: on or off here, add, remove" },
    Spec { name: "skills", aliases: &[], usage: "", summary: "skills agents read; install Cosmo's for every agent" },
    Spec { name: "plugins", aliases: &["plugin"], usage: "[add <owner/repo | folder>]", summary: "Cosmo plugins: on or off, update, remove, install" },
    Spec { name: "sources", aliases: &["linear", "jira", "tickets"], usage: "[words]", summary: "Linear and Jira issues; pick one to hand it to an agent" },
    Spec { name: "connect", aliases: &[], usage: "<linear | jira <site> <email>>", summary: "connect Linear or Jira (asks for the token; it goes to the keychain)" },
    Spec { name: "disconnect", aliases: &[], usage: "<linear | jira>", summary: "forget a Linear or Jira connection" },
    Spec { name: "machines", aliases: &["ssh", "remote"], usage: "[add <user@host | wsl:distro>]", summary: "saved SSH and WSL machines; open a folder on one" },
    Spec { name: "accounts", aliases: &["login"], usage: "", summary: "agent accounts: which one runs, add and sign in, remove" },
    Spec { name: "workspaces", aliases: &["recent", "projects"], usage: "", summary: "recent folders; pick one to open it here" },
    Spec { name: "cd", aliases: &["workspace", "ws"], usage: "<folder>", summary: "open another folder as the workspace" },
    Spec { name: "theme", aliases: &["colorscheme"], usage: "[id | new <id> [from]]", summary: "pick a theme, or start your own" },
    Spec { name: "layout", aliases: &[], usage: "<name>", summary: "switch layout (orbit, cockpit, arcade, zen or yours)" },
    Spec { name: "trust", aliases: &[], usage: "", summary: "let agents run in this folder" },
    Spec { name: "help", aliases: &["h", "?"], usage: "", summary: "keys and commands" },
    Spec { name: "quit", aliases: &["q", "q!", "qa", "qa!"], usage: "", summary: "leave (agents keep running in Cosmo's background core)" },
    Spec { name: "lights-out", aliases: &["shutdown"], usage: "", summary: "leave and stop every agent, the background core too" },
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Hire { agent: Option<String>, prompt: String },
    Fire,
    Layoff,
    Rehire,
    Standup,
    Rename(String),
    Remove,
    Label(String),
    Ask(String),
    Memo(String),
    AllHands(String),
    Handoff(String),
    Restart,
    Model(String),
    Access(String),
    Inbox,
    History(String),
    Tasks,
    Crew { name: Option<String>, prompt: String },
    Worktree(String),
    DropWorktree,
    Changes,
    Commit(String),
    Push,
    Pull,
    Prs,
    Issues,
    Ci,
    Usage,
    Ports,
    Notes,
    Doctor,
    Settings,
    Shell,
    Automations,
    Automate(String),
    Mcp(String),
    Skills,
    Plugins(String),
    Sources(String),
    Connect(String),
    Disconnect(String),
    Machines(String),
    Accounts,
    Workspaces,
    Cd(String),
    Edit { file: Option<String>, line: Option<u32> },
    Radar,
    Diagram { kind: Option<String>, title: String },
    Screen(String),
    /// None: the picker.
    Theme(Option<String>),
    /// A theme of your own, from another one (else the one in use).
    ThemeNew { id: String, from: Option<String> },
    Layout(String),
    Trust,
    Help,
    /// `!`: also when Neovim has unsaved changes.
    Quit { force: bool },
    LightsOut,
}

/// The spec a word names (a name or an alias).
pub fn lookup(word: &str) -> Option<&'static Spec> {
    COMMANDS.iter().find(|c| c.name == word || c.aliases.contains(&word))
}

/// Commands whose name or an alias starts with `prefix`, names first.
pub fn complete(prefix: &str) -> Vec<&'static Spec> {
    let prefix = prefix.trim_start_matches(':').trim();
    let mut v: Vec<&Spec> = COMMANDS.iter().filter(|c| c.name.starts_with(prefix)).collect();
    v.extend(COMMANDS.iter().filter(|c| !c.name.starts_with(prefix) && c.aliases.iter().any(|a| a.starts_with(prefix))));
    v
}

/// A typed line, your aliases (`config.toml`'s `[aliases]`) first: an
/// alias's text takes its place, and what was typed after it follows.
pub fn parse_with(line: &str, aliases: &std::collections::HashMap<String, String>) -> Result<Command, String> {
    let l = line.trim().trim_start_matches(':').trim();
    let (word, rest) = l.split_once(char::is_whitespace).map(|(w, r)| (w, r.trim())).unwrap_or((l, ""));
    match aliases.get(word) {
        Some(run) if rest.is_empty() => parse(run),
        Some(run) => parse(&format!("{run} {rest}")),
        None => parse(line),
    }
}

/// A typed line (with or without its `:`).
pub fn parse(line: &str) -> Result<Command, String> {
    let line = line.trim().trim_start_matches(':').trim();
    let (word, rest) = line.split_once(char::is_whitespace).map(|(w, r)| (w, r.trim())).unwrap_or((line, ""));
    if word.is_empty() {
        return Err("type a command; :help lists them".into());
    }
    let Some(spec) = lookup(word) else {
        let near = complete(word);
        return Err(match near.first() {
            Some(s) => format!("no command {word}: did you mean :{}?", s.name),
            None => format!("no command {word}; :help lists them"),
        });
    };
    let need = |what: &str| if rest.is_empty() { Err(format!(":{} needs {what}", spec.name)) } else { Ok(rest.to_string()) };
    Ok(match spec.name {
        "hire" => {
            let (agent, prompt) = match rest.split_once(char::is_whitespace) {
                _ if rest.is_empty() => (None, String::new()),
                Some((a, p)) if is_agent_word(a) => (Some(a.to_string()), p.trim().to_string()),
                None if is_agent_word(rest) => (Some(rest.to_string()), String::new()),
                _ => (None, rest.to_string()),
            };
            Command::Hire { agent, prompt }
        }
        "fire" => Command::Fire,
        "layoff" => Command::Layoff,
        "rehire" => Command::Rehire,
        "standup" => Command::Standup,
        "rename" => Command::Rename(need("a title")?),
        "remove" => Command::Remove,
        "label" => Command::Label(need("the box's text")?),
        "ask" => Command::Ask(rest.to_string()),
        "memo" => Command::Memo(need("a message")?),
        "all-hands" => Command::AllHands(need("a message")?),
        "handoff" => Command::Handoff(need("an agent")?),
        "restart" => Command::Restart,
        "model" => Command::Model(need("a model")?),
        "access" => {
            let a = need("cli, plan, auto or full")?;
            if !["cli", "plan", "auto", "full"].contains(&a.as_str()) {
                return Err(format!("access {a}? cli, plan, auto or full"));
            }
            Command::Access(a)
        }
        "inbox" => Command::Inbox,
        "history" => Command::History(rest.to_string()),
        "tasks" => Command::Tasks,
        "crew" => {
            let (name, prompt) = match rest.split_once(char::is_whitespace) {
                Some((n, p)) => (Some(n.to_string()), p.trim().to_string()),
                None if rest.is_empty() => (None, String::new()),
                None => (Some(rest.to_string()), String::new()),
            };
            Command::Crew { name, prompt }
        }
        "worktree" => Command::Worktree(rest.to_string()),
        "drop-worktree" => Command::DropWorktree,
        "changes" => Command::Changes,
        "commit" => Command::Commit(need("a message")?),
        "push" => Command::Push,
        "pull" => Command::Pull,
        "prs" => Command::Prs,
        "issues" => Command::Issues,
        "ci" => Command::Ci,
        "usage" => Command::Usage,
        "ports" => Command::Ports,
        "notes" => Command::Notes,
        "doctor" => Command::Doctor,
        "settings" => Command::Settings,
        "shell" => Command::Shell,
        "automations" => Command::Automations,
        "automate" => Command::Automate(need("a schedule and a prompt")?),
        "mcp" => Command::Mcp(rest.to_string()),
        "skills" => Command::Skills,
        "plugins" => Command::Plugins(rest.to_string()),
        "sources" => Command::Sources(rest.to_string()),
        "connect" => Command::Connect(need("linear, or jira with the site and your email")?),
        "disconnect" => Command::Disconnect(need("linear or jira")?),
        "machines" => Command::Machines(rest.to_string()),
        "accounts" => Command::Accounts,
        "workspaces" => Command::Workspaces,
        "cd" => Command::Cd(need("a folder")?),
        "edit" => {
            if rest.is_empty() {
                Command::Edit { file: None, line: None }
            } else {
                // `file:42`, or Vim's `+42 file`.
                let (file, line) = match rest.strip_prefix('+').and_then(|r| r.split_once(char::is_whitespace)) {
                    Some((n, f)) => (f.trim().to_string(), n.parse().ok()),
                    None => match rest.rsplit_once(':') {
                        Some((f, n)) if !f.is_empty() && n.parse::<u32>().is_ok() => (f.to_string(), n.parse().ok()),
                        _ => (rest.to_string(), None),
                    },
                };
                Command::Edit { file: Some(file), line }
            }
        }
        "radar" => Command::Radar,
        "diagram" => {
            let (kind, title) = match rest.split_once(char::is_whitespace) {
                Some((k, t)) if cosmo_core::diagrams::Kind::from_id(k).is_some() => (Some(k.to_string()), t.trim().to_string()),
                None if cosmo_core::diagrams::Kind::from_id(rest).is_some() => (Some(rest.to_string()), String::new()),
                _ => (None, rest.to_string()),
            };
            Command::Diagram { kind, title }
        }
        "screen" => Command::Screen(need("a screen's name")?),
        "theme" => match rest.split_whitespace().collect::<Vec<_>>()[..] {
            [] => Command::Theme(None),
            ["new"] => return Err(":theme new needs a name for it".into()),
            ["new", id] => Command::ThemeNew { id: id.to_string(), from: None },
            ["new", id, from] | ["new", id, "from", from] => Command::ThemeNew { id: id.to_string(), from: Some(from.to_string()) },
            [id] => Command::Theme(Some(id.to_string())),
            _ => return Err("usage: :theme [id | new <id> [from]]".into()),
        },
        "layout" => {
            let l = need("a layout")?;
            let known = crate::ui::tree::available();
            if !known.iter().any(|(n, _)| *n == l) {
                return Err(format!("no layout {l}: {}", known.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", ")));
            }
            Command::Layout(l)
        }
        "trust" => Command::Trust,
        "help" => Command::Help,
        "quit" => Command::Quit { force: word.ends_with('!') },
        "lights-out" => Command::LightsOut,
        other => return Err(format!(":{other} is not ready yet")),
    })
}

/// A word that names one of Cosmo's agents (`claude_code`, `codex` …).
fn is_agent_word(w: &str) -> bool {
    cosmo_core::providers::AgentKind::all().any(|k| k.id().eq_ignore_ascii_case(w) || k.label().eq_ignore_ascii_case(w))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_aliases_parse_alike() {
        assert_eq!(parse(":layoff"), Ok(Command::Layoff));
        assert_eq!(parse("stop-all"), Ok(Command::Layoff));
        assert_eq!(parse("fire"), Ok(Command::Fire));
        assert_eq!(parse(":reopen"), Ok(Command::Rehire));
        assert_eq!(parse(":q!"), Ok(Command::Quit { force: true }));
        assert_eq!(parse(":q"), Ok(Command::Quit { force: false }));
        assert_eq!(parse(":theme"), Ok(Command::Theme(None)));
        assert_eq!(parse(":colorscheme kosmos"), Ok(Command::Theme(Some("kosmos".into()))));
        assert_eq!(parse(":theme new sakura from arcade"), Ok(Command::ThemeNew { id: "sakura".into(), from: Some("arcade".into()) }));
        assert!(parse(":theme new").is_err());
        assert_eq!(parse(":layout cockpit"), Ok(Command::Layout("cockpit".into())));
        assert!(parse(":layout disco").is_err());
        assert!(parse(":theme a b c d").is_err());
        assert_eq!(parse(":layof").unwrap_err(), "no command layof: did you mean :layoff?");
    }

    #[test]
    fn hire_takes_an_agent_and_a_message() {
        assert_eq!(parse(":hire"), Ok(Command::Hire { agent: None, prompt: String::new() }));
        assert_eq!(parse(":hire codex"), Ok(Command::Hire { agent: Some("codex".into()), prompt: String::new() }));
        assert_eq!(parse(":hire codex fix the flaky test"), Ok(Command::Hire { agent: Some("codex".into()), prompt: "fix the flaky test".into() }));
        assert_eq!(parse(":new fix the flaky test"), Ok(Command::Hire { agent: None, prompt: "fix the flaky test".into() }));
    }

    #[test]
    fn edit_takes_a_line_either_way() {
        assert_eq!(parse(":e src/main.rs:42"), Ok(Command::Edit { file: Some("src/main.rs".into()), line: Some(42) }));
        assert_eq!(parse(":e +7 src/main.rs"), Ok(Command::Edit { file: Some("src/main.rs".into()), line: Some(7) }));
        assert_eq!(parse(":nvim notes.md"), Ok(Command::Edit { file: Some("notes.md".into()), line: None }));
        assert_eq!(parse(":e"), Ok(Command::Edit { file: None, line: None }));
    }

    #[test]
    fn your_aliases_run_with_what_follows() {
        let mine: std::collections::HashMap<String, String> = [("ship".to_string(), "standup".to_string()), ("cc".to_string(), "hire claude_code".to_string())].into();
        assert!(matches!(parse_with(":ship", &mine), Ok(Command::Standup)));
        match parse_with("cc fix the tests", &mine) {
            Ok(Command::Hire { agent, prompt }) => {
                assert_eq!(agent.as_deref(), Some("claude_code"));
                assert_eq!(prompt, "fix the tests");
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(parse_with("standup", &mine), Ok(Command::Standup)), "commands still work");
    }

    #[test]
    fn completion_finds_names_then_aliases() {
        let names: Vec<&str> = complete("st").iter().map(|s| s.name).collect();
        assert_eq!(names, ["standup", "fire", "layoff"], "standup by name; stop and stop-all by alias");
        assert!(complete("").len() == COMMANDS.len());
        // Every name and alias is unique.
        let mut all: Vec<&str> = COMMANDS.iter().flat_map(|c| std::iter::once(c.name).chain(c.aliases.iter().copied())).collect();
        let n = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), n);
    }
}
