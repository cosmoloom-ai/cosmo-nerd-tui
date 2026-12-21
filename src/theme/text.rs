//! Every word the TUI draws, by key, with its English default. A theme's
//! `[text]` changes any of them (`"mascot.quiet" = "Тишина на орбите."`).
//! `{placeholders}` are filled in where the text is drawn; a key ending in
//! `_one` is used when the number is 1.

/// (key, default). `cosmo-nerd-tui theme texts` prints them.
pub const TEXTS: &[(&str, &str)] = &[
    // Orbit, the mascot, says what is going on.
    ("mascot.quiet", "All quiet in orbit."),
    ("mascot.working", "{working} agents at work."),
    ("mascot.working_one", "1 agent at work."),
    ("mascot.needs", "{needs} sessions need you!"),
    ("mascot.needs_one", "1 session needs you!"),
    // Session states.
    ("state.queued", "queued"),
    ("state.working", "working"),
    ("state.needs_you", "needs you"),
    ("state.waiting", "waiting"),
    ("state.idle", "idle"),
    ("state.done", "done"),
    ("state.failed", "failed"),
    ("state.stopped", "stopped"),
    // Where the keyboard goes, by tab.
    ("mode.sessions", "AGENT"),
    ("mode.code", "NVIM"),
    ("mode.diagrams", "DIAGRAM"),
    ("mode.screens", "SCREENS"),
    // Key hints: what each does.
    ("hint.prefix", "then"),
    ("hint.command", "command"),
    ("hint.new", "new"),
    ("hint.switch", "switch"),
    ("hint.tabs", "tabs"),
    ("hint.code", "code"),
    ("hint.theme", "theme"),
    ("hint.layout", "layout"),
    ("hint.help", "help"),
    ("hint.quit", "quit"),
    ("hint.open_file", "open file"),
    ("hint.add", "add"),
    ("hint.connect", "connect"),
    ("hint.rename", "rename"),
    ("hint.type", "type"),
    ("hint.delete", "delete"),
    ("hint.arrange", "arrange"),
    ("hint.undo", "undo"),
    ("hint.redo", "redo"),
    ("hint.save", "save"),
    ("hint.fit", "fit"),
    ("hint.open", "open in browser"),
    ("hint.pick", "pick"),
    // Worktrees and the radar.
    ("worktrees.radar", "Radar"),
    ("radar.conflict", "conflict"),
    ("radar.overlap", "overlap"),
    ("telemetry.alerts", "Alerts"),
    // Diagrams.
    ("diagrams.new", "New diagram"),
    ("diagrams.new_key", ":diagram"),
    ("inspector.title", "Inspector"),
    ("inspector.nothing", "Nothing picked"),
    ("inspector.type", "type"),
    ("inspector.id", "id"),
    ("inspector.at", "at"),
    ("inspector.edges", "edges"),
    ("inspector.edges_count", "{in} in · {out} out"),
    ("inspector.add", "Add"),
    ("inspector.mouse", "Mouse"),
    ("inspector.drag", "drag a box to move it"),
    ("inspector.menu", "right click: its menu"),
    ("inspector.zoom", "scroll to zoom"),
    // Screens.
    ("screens.note", "Screens open in your browser."),
    ("screens.open", "open  enter"),
    // Status lines.
    ("status.context", "context"),
    ("status.press_start", "PRESS START"),
    ("status.vim_right", "[{meter}] ctx {ctx}%  wt:{worktrees} radar:{radar} "),
    ("rule.err", "!!"),
    ("rule.warn", "!"),
    // Cockpit.
    ("mission.label", "mission "),
    ("mission.clock", "T+ {clock}:{secs:02}"),
    ("gauges.working", "working"),
    ("gauges.needs", "needs you"),
    ("gauges.live", "live"),
    ("gauges.radar", "radar"),
    ("crew.context", "CTX"),
    // Arcade.
    ("scores.player", "1UP"),
    ("scores.stage", "STAGE"),
    ("scores.credits", "CREDITS"),
    ("cards.player", "P{n}"),
    ("cards.hp", "HP"),
    ("cards.score", "SCORE"),
    ("worldmap.conflict", "BOSS FIGHT"),
    ("worldmap.overlap", "TRAP"),
    ("worldmap.mark_conflict", "✖"),
    ("worldmap.mark_overlap", "!"),
    ("worldmap.mark_main", "★"),
    ("worldmap.mark", "●"),
    ("worldmap.link", "┃"),
    // The editor's mode line.
    ("editor.mode", "NORMAL"),
    // Menus and questions.
    ("menu.themes", "Themes"),
    ("menu.themes_yours", "yours"),
    ("menu.themes_builtin", "built-in"),
    ("menu.themes_unreadable", "cannot be read: theme check says why"),
    ("menu.themes_warnings", "{n} warnings"),
    ("menu.new_theme", "New theme…"),
    ("menu.new_theme_about", "start your own from this one"),
    ("menu.themes_folder", "Yours: {dir}"),
    ("menu.themes_note", "Save a theme file and it shows here as you edit."),
    ("menu.commands", "Commands"),
    ("menu.open_code", "Open its code"),
    ("menu.open_code_about", "Neovim in its worktree"),
    ("menu.fire", "Fire"),
    ("menu.fire_about", "stop this agent; the session stays"),
    ("menu.rehire", "Rehire"),
    ("menu.rehire_about", "bring it back"),
    ("menu.standup", "Standup"),
    ("menu.standup_about", "what every agent is doing"),
    ("menu.box", "Box"),
    ("menu.connect", "Connect"),
    ("menu.connect_about", "then click the box it points to"),
    ("menu.change_type", "Change type"),
    ("menu.change_type_about", "the next type of this diagram"),
    ("menu.arrange", "Arrange all"),
    ("menu.arrange_about", "lay every box out again"),
    ("menu.delete", "Delete"),
    ("menu.delete_about", "the box and its lines"),
    ("menu.open_browser", "Open in browser"),
    ("menu.open_browser_about", "your default browser"),
    ("menu.radar", "Radar"),
    ("pane.no_sessions", "No agents yet"),
    ("pane.no_sessions_hint", "Press {key} to hire one, or type :hire and what it should do."),
    ("pane.untrusted", "This folder is not trusted yet"),
    ("pane.untrusted_hint", "Agents run commands in it. :trust allows that (the desktop app asks the same)."),
    ("pane.starting", "Starting {agent}…"),
    ("pane.stopped", "{title} has stopped"),
    ("pane.stopped_hint", ":rehire brings it back where it left off. Its last lines:"),
    ("pane.no_nvim", "Neovim was not found"),
    ("pane.no_nvim_hint", "Install Neovim, or set editor = \"/path/to/nvim\" in config.toml."),
    ("pane.nvim_starting", "Starting Neovim…"),
    ("pane.nvim_failed", "Neovim did not start"),
    ("notice.needs", "{title} needs you"),
    ("notice.done", "{title} finished"),
    ("notice.nvim_closed", "Neovim closed; the Code tab starts it again"),
    ("mode.prefix", "COSMO"),
    ("trust.title", "Trust this folder?"),
    ("trust.question", "Agents run commands in {folder}."),
    ("trust.note", "Only trust folders you know. Cosmo remembers the answer."),
    ("trust.yes", "trust it"),
    ("trust.no", "not now"),
    ("quit.title", "Unsaved changes"),
    ("quit.question", "Neovim has {n} buffers with changes not written."),
    ("quit.question_one", "Neovim has a buffer with changes not written."),
    ("quit.yes", "leave anyway"),
    ("quit.no", "stay"),
    ("menu.agents", "Hire an agent"),
    ("menu.agent_missing", "not installed"),
    ("menu.rename", "Rename"),
    ("menu.rename_about", "give it another title"),
    ("menu.remove", "Remove"),
    ("menu.remove_about", "forget the session; its worktree stays"),
    ("menu.new_diagram", "New diagram"),
    ("menu.wt_code", "Open in Neovim"),
    ("menu.wt_code_about", "the Code tab works in it"),
    ("menu.wt_hire", "Hire an agent here"),
    ("menu.wt_hire_about", "it starts in this worktree"),
    ("menu.wt_changes", "Changes"),
    ("menu.wt_changes_about", "stage, commit, push"),
    ("menu.wt_drop", "Delete"),
    ("menu.wt_drop_about", "the worktree and its folder"),
    ("menu.memo", "Send a message"),
    ("menu.memo_about", "typed into its conversation"),
    ("menu.handoff", "Hand off"),
    ("menu.handoff_about", "another agent continues it"),
    ("menu.restart", "Restart"),
    ("menu.restart_about", "the same conversation, a fresh start"),
    ("menu.search", "type to search · ↑↓ move · enter picks"),
    ("menu.close", "close"),
    ("menu.history", "Past conversations"),
    ("menu.tasks", "Tasks"),
    ("menu.crews", "Crews"),
    ("menu.inbox", "Inbox"),
    ("menu.prs", "Pull requests"),
    ("menu.issues", "Issues"),
    ("menu.ci", "CI runs"),
    ("menu.ports", "Listening ports"),
    ("menu.notes", "Notes for agents"),
    ("menu.new_note", "New note"),
    ("menu.changes", "Changes"),
    ("menu.settings", "Settings"),
    ("menu.settings_cosmo", "Cosmo's settings"),
    ("menu.settings_tui", "This TUI's settings"),
    ("changes.commit", "Commit everything…"),
    ("changes.commit_about", "type the message"),
    ("changes.stage_all", "Stage everything"),
    ("changes.push", "Push"),
    ("changes.staged", "staged"),
    ("changes.open", "Open in Neovim"),
    ("changes.diff", "Show the diff"),
    ("changes.stage", "Stage"),
    ("changes.unstage", "Unstage"),
    ("changes.discard", "Discard the change"),
    ("changes.discard_about", "its changes are lost"),
    ("changes.discard_yes", "discard"),
    ("drop.title", "Delete this worktree?"),
    ("drop.question", "The {branch} worktree and its folder go; the branch stays."),
    ("drop.dirty", "{n} files have changes not committed; they are lost:"),
    ("drop.dirty_one", "A file has changes not committed; they are lost:"),
    ("drop.note", "Its sessions stay in the list."),
    ("drop.yes", "delete it"),
    ("inbox.approve", "approve"),
    ("inbox.deny", "deny"),
    ("inbox.reply", "reply:"),
    ("gh.open", "Open in the browser"),
    ("gh.pr_worktree", "Check it out in a worktree"),
    ("gh.hand_over", "Hand it to an agent"),
    ("gh.hand_over_about", "a new session works on it"),
    ("ci.log", "Show the failing log"),
    ("ci.log_about", "in Neovim"),
    ("ci.fix", "Have an agent fix it"),
    ("ci.fix_about", "a new session gets the log"),
    ("ports.stop", "Stop this server?"),
    ("ports.yes", "stop it"),
    ("usage.title", "Plan limits"),
    ("usage.none", "No agent has reported its limits yet."),
    ("doctor.title", "Checkup"),
    ("notice.preview_only", "That works on a workspace: run cosmo-nerd-tui in a folder"),
    ("notice.no_session", "No session is selected"),
    ("notice.sent", "Sent"),
    ("notice.sent_to", "Sent to {n} agents"),
    ("notice.sent_to_one", "Sent to one agent"),
    ("notice.reading", "Reading…"),
    ("notice.working", "Working…"),
    ("notice.none", "Nothing there"),
    ("notice.no_tasks", "No tasks in this workspace yet"),
    ("notice.no_crews", "No crews yet: the desktop app makes them, or .cosmo/crews.json"),
    ("notice.not_git", "This folder is not a git repository"),
    ("notice.no_gh", "The GitHub CLI (gh) is not installed or not signed in"),
    ("notice.no_ports", "No servers are listening"),
    ("notice.inbox_empty", "Nothing waits on you"),
    ("notice.answered", "Answered"),
    ("notice.opened", "Opened in your browser"),
    ("notice.no_cli", "No cosmo command found, so agents cannot report or ask: install the Cosmo app or cosmo-cli (:doctor)"),
    ("notice.clean", "No changes"),
    ("notice.committed", "Committed"),
    ("notice.pushed", "Pushed"),
    ("notice.pulled", "Pulled"),
    ("notice.staged", "Staged"),
    ("notice.unstaged", "Unstaged"),
    ("notice.discarded", "Discarded"),
    ("notice.stopped", "Stopped"),
    ("notice.applied_now", "{what}: from now on"),
    ("notice.applied_later", "{what}: from its next start"),
    ("notice.pick_worktree", "Pick a worktree in the list first"),
    ("notice.main_stays", "The main checkout cannot be deleted"),
    ("notice.worktree_busy", "Agents are running in it: :fire them first"),
    ("notice.worktree_making", "Making the worktree…"),
    ("notice.worktree_ready", "Worktree ready: {branch}"),
    ("notice.worktree_failed", "The worktree was not made"),
    ("notice.worktree_dropped", "Worktree deleted"),
    ("layoff.title", "Layoff"),
    ("layoff.question", "Stop all {n} running agents?"),
    ("layoff.note", "Their sessions stay; :rehire brings one back."),
    ("layoff.yes", "lay them off"),
    ("layoff.no", "keep them"),
    // Plain terminals (:shell) and sign-ins (:accounts).
    ("shell.kind", "Terminal"),
    ("shell.title", "Terminal {n}"),
    ("pane.shell_starting", "Starting the terminal…"),
    ("pane.shell_failed", "The terminal could not start"),
    ("notice.closed", "Closed"),
    // Scheduled automations.
    ("menu.automations", "Automations"),
    ("auto.none", "No automations yet. :automate daily 09:00 <prompt> makes one."),
    ("auto.new", "New automation…"),
    ("auto.new_about", "a schedule, then what the agent does"),
    ("auto.paused", "paused"),
    ("auto.next", "next {when}"),
    ("auto.elsewhere", "another workspace"),
    ("auto.run_now", "Run now"),
    ("auto.run_now_about", "starts it at once, without the precheck"),
    ("auto.pause", "Pause"),
    ("auto.resume", "Resume"),
    ("auto.runs", "Past runs"),
    ("auto.delete", "Delete"),
    ("auto.no_runs", "It has not run yet."),
    ("auto.added", "Added {name}: {schedule}, next run {when}"),
    ("auto.deleted", "Deleted {name}"),
    ("auto.started", "Automation started: {name}"),
    ("auto.delete_title", "Delete the automation?"),
    ("auto.delete_question", "{name} stops running; its past runs are forgotten."),
    ("auto.err_queued", "its last run has not started yet"),
    ("auto.err_still_running", "its last run is still working"),
    ("auto.err_agent_failed", "the agent failed"),
    ("auto.err_not_installed", "{agent} is not installed"),
    ("auto.err_folder", "{path} is not there"),
    ("auto.err_closed", "Cosmo closed before it started"),
    ("auto.err_missed", "Cosmo was not running at the time"),
    ("auto.err_precheck_lost", "the precheck stopped without an answer"),
    ("auto.err_no_such", "no automation {id}"),
    ("auto.err_other_workspace", "it runs in another workspace: open that one"),
    ("auto.bad_schedule", "a schedule first: hourly, daily, weekdays, weekly, or a cron in quotes"),
    // MCP servers, skills, plugins.
    ("menu.mcp", "MCP servers"),
    ("mcp.on_here", "on here"),
    ("mcp.off_here", "off here"),
    ("mcp.add", "Add a server…"),
    ("mcp.add_about", "a command line, a URL or a JSON config"),
    ("mcp.turn_on", "Turn on in this workspace"),
    ("mcp.turn_off", "Turn off in this workspace"),
    ("mcp.remove", "Remove"),
    ("mcp.added", "Added {name}"),
    ("mcp.removed", "Removed {name}"),
    ("mcp.none", "Nothing to add there: a command (npx -y …), a URL or a JSON config"),
    ("menu.skills", "Skills"),
    ("skills.install", "Install Cosmo's skills for every agent"),
    ("skills.update", "Update Cosmo's skills for every agent"),
    ("skills.uninstall", "Remove Cosmo's skills from the agents"),
    ("skills.about", "in each agent's own skills folder"),
    ("skills.placed", "Skills: {written} written, {linked} linked, {unchanged} as they were"),
    ("skills.removed", "Skills removed: {removed}"),
    ("skills.built_in", "Cosmo"),
    ("skills.workspace", "this workspace"),
    ("menu.plugins", "Plugins"),
    ("plugins.none", "No plugins yet. :plugins add owner/repo installs one."),
    ("plugins.add", "Install a plugin…"),
    ("plugins.add_about", "owner/repo from GitHub, or a folder"),
    ("plugins.on", "on"),
    ("plugins.off", "off"),
    ("plugins.enable", "Turn on"),
    ("plugins.disable", "Turn off"),
    ("plugins.update", "Update"),
    ("plugins.log", "Its log"),
    ("plugins.remove", "Remove"),
    ("plugins.install_title", "Install {name} {version}?"),
    ("plugins.install_note", "A plugin runs these commands on this computer:"),
    ("plugins.install_yes", "install"),
    ("plugins.installed", "Installed {name}"),
    ("plugins.removed", "Removed {name}"),
    ("plugins.up_to_date", "{name} is up to date"),
    ("plugins.remove_title", "Remove the plugin?"),
    ("plugins.pane", "a pane of the plugin"),
    ("plugins.ran", "Started {name}"),
    ("plugins.remove_question", "{name} and its skills are removed."),
    // Linear and Jira.
    ("menu.sources", "Issues"),
    ("sources.none_title", "Connect Linear or Jira"),
    ("sources.none", "Nothing is connected yet:"),
    ("sources.how_linear", "  :connect linear              (a personal API key)"),
    ("sources.how_jira", "  :connect jira <site> <email>  (an API token)"),
    ("sources.token_linear", "Linear API key"),
    ("sources.token_jira", "Jira API token"),
    ("sources.connected", "Connected to {provider} as {account}"),
    ("sources.disconnected", "Forgot the {provider} connection"),
    ("sources.not_connected", "{provider} is not connected"),
    ("sources.hand_over", "Hand it to an agent"),
    ("sources.open", "Open in the browser"),
    // Machines and workspaces.
    ("menu.machines", "Machines"),
    ("machines.none", "No machines yet. :machines add user@host saves one."),
    ("machines.open", "Open a folder on it"),
    ("machines.remove", "Remove"),
    ("machines.folder", "Folder on {name}"),
    ("machines.added", "Saved {name}"),
    ("machines.removed", "Removed {name}"),
    ("machines.opening", "Connecting to {name}…"),
    ("menu.workspaces", "Recent workspaces"),
    ("workspaces.none", "No recent folders yet"),
    ("workspaces.opened", "Opened {folder}"),
    ("workspaces.not_a_folder", "{folder} is not a folder"),
    // Agent accounts.
    ("menu.accounts", "Accounts"),
    ("account.in_use", "in use"),
    ("account.own", "The agent's own sign-in"),
    ("account.own_about", "what it uses outside Cosmo"),
    ("account.add", "New {provider} account"),
    ("account.add_about", "signs in, in a terminal here"),
    ("account.use", "Use this one"),
    ("account.sign_in", "Sign in again"),
    ("account.remove", "Remove"),
    ("account.signed_out", "not signed in"),
    ("account.label", "Account {n}"),
    ("account.login_title", "Sign in: {provider}"),
    ("account.signing_in", "signing in"),
    ("account.signed_in", "{title}: signed in"),
    ("account.not_signed_in", "{title}: not signed in"),
    ("account.using", "{provider}: {account}"),
    ("account.removed", "Removed {account}"),
    ("account.no_login", "{agent} has no sign-in command"),
];

/// A key's default.
pub fn default(key: &str) -> Option<&'static str> {
    TEXTS.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

/// Every key.
pub fn keys() -> Vec<&'static str> {
    TEXTS.iter().map(|(k, _)| *k).collect()
}

/// `template` with `{name}` and `{name:spec}` filled in by `var`; None
/// when a name has no value. Specs: a width (`{n:3}`), zero padded
/// (`{n:02}`), aligned (`{x:<10}`, `{x:>4}`, `{x:^9}`). `{{` is a brace.
pub fn fill_in(template: &str, var: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let mut out = String::new();
    let mut cs = template.chars().peekable();
    while let Some(c) = cs.next() {
        match c {
            '{' if cs.peek() == Some(&'{') => {
                cs.next();
                out.push('{');
            }
            '}' if cs.peek() == Some(&'}') => {
                cs.next();
                out.push('}');
            }
            '{' => {
                let mut name = String::new();
                for d in cs.by_ref() {
                    if d == '}' {
                        break;
                    }
                    name.push(d);
                }
                let (name, spec) = name.split_once(':').unwrap_or((&name, ""));
                let v = var(name.trim())?;
                out.push_str(&pad(&v, spec));
            }
            c => out.push(c),
        }
    }
    Some(out)
}

fn pad(v: &str, spec: &str) -> String {
    use unicode_width::UnicodeWidthStr;
    if spec.is_empty() {
        return v.to_string();
    }
    let (align, rest) = match spec.chars().next() {
        Some(a @ ('<' | '>' | '^')) => (Some(a), &spec[1..]),
        _ => (None, spec),
    };
    let zero = rest.starts_with('0') && align.is_none();
    let Ok(w) = rest.parse::<usize>() else { return v.to_string() };
    let have = v.width();
    if have >= w {
        return v.to_string();
    }
    let fill = w - have;
    let numeric = v.parse::<f64>().is_ok();
    match align.unwrap_or(if numeric { '>' } else { '<' }) {
        '>' => format!("{}{v}", if zero { "0" } else { " " }.repeat(fill)),
        '^' => format!("{}{v}{}", " ".repeat(fill / 2), " ".repeat(fill - fill / 2)),
        _ => format!("{v}{}", " ".repeat(fill)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_fill_in_and_pad() {
        let var = |k: &str| match k {
            "n" => Some("3".to_string()),
            "agent" => Some("Codex".to_string()),
            _ => None,
        };
        assert_eq!(fill_in("Channel {n:02} · {agent}", &var).as_deref(), Some("Channel 03 · Codex"));
        assert_eq!(fill_in("[{agent:<7}] {n:3} {{x}}", &var).as_deref(), Some("[Codex  ]   3 {x}"));
        assert_eq!(fill_in("{agent} · {title}", &var), None, "a name without a value leaves the text out");
        let mut seen = std::collections::HashSet::new();
        for (k, _) in TEXTS {
            assert!(seen.insert(*k), "{k} twice");
        }
    }
}
