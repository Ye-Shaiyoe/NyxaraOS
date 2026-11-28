#![allow(dead_code)]

extern crate alloc;

#[path = "../rust/src/shell_lang.rs"]
mod shell_lang;

use shell_lang::{ChainOp, RedirectMode, ShellState};

#[test]
fn parses_quotes_escapes_and_comments() {
    let state = ShellState::new();
    let list = state
        .parse_command_line(r#"echo "hello   world" 'a|b>c' foo\ bar "" '' # trailing comment"#)
        .unwrap();

    assert_eq!(list.len(), 1);
    assert_eq!(list[0].op, ChainOp::Always);
    assert_eq!(list[0].pipeline.commands.len(), 1);
    assert_eq!(
        list[0].pipeline.commands[0].args,
        vec!["echo", "hello   world", "a|b>c", "foo bar", "", ""]
    );
}

#[test]
fn expands_env_variables_and_exit_status() {
    let mut state = ShellState::new();
    state.set_env("NAME", "Nyxara");
    state.set_status(42);

    let list = state
        .parse_command_line(r#"echo "Hi $NAME" '${NAME}' ${NAME}_OS $? ~ ~/notes.txt"#)
        .unwrap();

    assert_eq!(
        list[0].pipeline.commands[0].args,
        vec!["echo", "Hi Nyxara", "${NAME}", "Nyxara_OS", "42", "/", "/notes.txt"]
    );
}

#[test]
fn parses_chaining_pipelines_and_redirections() {
    let state = ShellState::new();
    let list = state
        .parse_command_line("ls /bin | grep -i hello > out.txt && cat < out.txt >> log.txt || echo fail; pwd")
        .unwrap();

    assert_eq!(list.len(), 4);

    assert_eq!(list[0].op, ChainOp::Always);
    assert_eq!(list[0].pipeline.commands.len(), 2);
    assert_eq!(list[0].pipeline.commands[0].args, vec!["ls", "/bin"]);
    assert_eq!(list[0].pipeline.commands[1].args, vec!["grep", "-i", "hello"]);
    assert_eq!(
        list[0].pipeline.commands[1].stdout_redirect,
        Some((RedirectMode::Truncate, String::from("out.txt")))
    );

    assert_eq!(list[1].op, ChainOp::And);
    assert_eq!(list[1].pipeline.commands[0].args, vec!["cat"]);
    assert_eq!(
        list[1].pipeline.commands[0].stdin_file,
        Some(String::from("out.txt"))
    );
    assert_eq!(
        list[1].pipeline.commands[0].stdout_redirect,
        Some((RedirectMode::Append, String::from("log.txt")))
    );

    assert_eq!(list[2].op, ChainOp::Or);
    assert_eq!(list[2].pipeline.commands[0].args, vec!["echo", "fail"]);

    assert_eq!(list[3].op, ChainOp::Always);
    assert_eq!(list[3].pipeline.commands[0].args, vec!["pwd"]);
}

#[test]
fn expands_aliases_without_infinite_recursion() {
    let mut state = ShellState::new();
    state.set_alias("ls", "ls -l");
    state.set_alias("ll", "ls -a");
    state.set_alias("check", "sysinfo && uptime");

    let list1 = state.parse_command_line("ll /bin").unwrap();
    assert_eq!(list1[0].pipeline.commands[0].args, vec!["ls", "-l", "-a", "/bin"]);

    // Quoted command bypasses alias expansion
    let list2 = state.parse_command_line("'ls' /bin").unwrap();
    assert_eq!(list2[0].pipeline.commands[0].args, vec!["ls", "/bin"]);

    // Alias containing chaining operator
    let list3 = state.parse_command_line("check").unwrap();
    assert_eq!(list3.len(), 2);
    assert_eq!(list3[0].pipeline.commands[0].args, vec!["sysinfo"]);
    assert_eq!(list3[1].op, ChainOp::And);
    assert_eq!(list3[1].pipeline.commands[0].args, vec!["uptime"]);
}

#[test]
fn rejects_syntax_errors_cleanly() {
    let state = ShellState::new();
    assert!(state.parse_command_line("echo \"unclosed").is_err());
    assert!(state.parse_command_line("echo 'unclosed").is_err());
    assert!(state.parse_command_line("ls |").is_err());
    assert!(state.parse_command_line("| ls").is_err());
    assert!(state.parse_command_line("echo hi >").is_err());
    assert!(state.parse_command_line("> out.txt").is_err());
    assert!(state.parse_command_line("echo hi &&").is_err());
    assert!(state.parse_command_line("echo ${}").is_err());
}

#[test]
fn splits_chained_sources_respecting_quotes() {
    let state = ShellState::new();
    let segs = state
        .split_chained_sources(r#"export X="a && b; c" && echo $X || echo 'fail;ok'; pwd"#)
        .unwrap();

    assert_eq!(segs.len(), 4);
    assert_eq!(segs[0], (ChainOp::Always, String::from(r#"export X="a && b; c""#)));
    assert_eq!(segs[1], (ChainOp::And, String::from("echo $X")));
    assert_eq!(segs[2], (ChainOp::Or, String::from("echo 'fail;ok'")));
    assert_eq!(segs[3], (ChainOp::Always, String::from("pwd")));
}

