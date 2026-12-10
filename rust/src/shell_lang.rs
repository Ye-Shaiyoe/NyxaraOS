use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedirectMode {
    Truncate,
    Append,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChainOp {
    Always,
    And,
    Or,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimpleCommand {
    pub args: Vec<String>,
    pub stdin_file: Option<String>,
    pub stdout_redirect: Option<(RedirectMode, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pipeline {
    pub commands: Vec<SimpleCommand>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainedPipeline {
    pub op: ChainOp,
    pub pipeline: Pipeline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpKind {
    Pipe,
    Semi,
    And,
    Or,
    RedirectOut,
    RedirectAppend,
    RedirectIn,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Word { text: String, quoted: bool },
    Op(OpKind),
}

pub struct ShellState {
    env: BTreeMap<String, String>,
    aliases: BTreeMap<String, String>,
    last_status: i32,
}

impl ShellState {
    pub fn new() -> Self {
        let mut env = BTreeMap::new();
        env.insert(String::from("PATH"), String::from("/bin"));
        env.insert(String::from("HOME"), String::from("/"));
        env.insert(String::from("USER"), String::from("root"));
        env.insert(String::from("HOSTNAME"), String::from("nyxara"));
        env.insert(String::from("SHELL"), String::from("/bin/nyxsh"));
        env.insert(String::from("PWD"), String::from("/"));

        Self {
            env,
            aliases: BTreeMap::new(),
            last_status: 0,
        }
    }

    pub fn last_status(&self) -> i32 {
        self.last_status
    }

    pub fn set_status(&mut self, code: i32) {
        self.last_status = code;
    }

    pub fn get_env(&self, key: &str) -> Option<&str> {
        self.env.get(key).map(|s| s.as_str())
    }

    pub fn set_env(&mut self, key: &str, val: &str) {
        self.env.insert(String::from(key), String::from(val));
    }

    pub fn unset_env(&mut self, key: &str) -> bool {
        self.env.remove(key).is_some()
    }

    pub fn env_entries(&self) -> impl Iterator<Item = (&String, &String)> {
        self.env.iter()
    }

    pub fn get_alias(&self, name: &str) -> Option<&str> {
        self.aliases.get(name).map(|s| s.as_str())
    }

    pub fn set_alias(&mut self, name: &str, val: &str) {
        self.aliases.insert(String::from(name), String::from(val));
    }

    pub fn unset_alias(&mut self, name: &str) -> bool {
        self.aliases.remove(name).is_some()
    }

    pub fn alias_entries(&self) -> impl Iterator<Item = (&String, &String)> {
        self.aliases.iter()
    }

    pub fn parse_command_line(&self, input: &str) -> Result<Vec<ChainedPipeline>, String> {
        let raw_tokens = self.tokenize(input)?;
        if raw_tokens.is_empty() {
            return Ok(Vec::new());
        }

        let tokens = self.expand_aliases(raw_tokens)?;
        if tokens.is_empty() {
            return Ok(Vec::new());
        }

        parse_chained_pipelines(&tokens)
    }

    /// Split a command line into chained pipeline source segments (`;`, `&&`, `||`)
    /// while validating overall syntax up front, so variables/aliases set by an
    /// earlier segment are visible to subsequent segments on the same line.
    pub fn split_chained_sources(&self, input: &str) -> Result<Vec<(ChainOp, String)>, String> {
        // Validate full-line syntax first (unclosed quotes, invalid operators, etc.)
        let _ = self.parse_command_line(input)?;

        let bytes = input.as_bytes();
        let len = bytes.len();
        let mut i = 0;
        let mut seg_start = 0;
        let mut next_op = ChainOp::Always;
        let mut in_single = false;
        let mut in_double = false;
        let mut segments = Vec::new();

        while i < len {
            let b = bytes[i];
            if in_single {
                if b == b'\'' {
                    in_single = false;
                }
                i += 1;
                continue;
            }
            if in_double {
                if b == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if b == b'"' {
                    in_double = false;
                }
                i += 1;
                continue;
            }

            if b == b'\\' && i + 1 < len {
                i += 2;
                continue;
            }
            if b == b'\'' {
                in_single = true;
                i += 1;
                continue;
            }
            if b == b'"' {
                in_double = true;
                i += 1;
                continue;
            }
            if b == b'#' && (i == seg_start || bytes[i - 1].is_ascii_whitespace()) {
                while i < len && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }

            let op_match = if b == b';' {
                Some((1, ChainOp::Always))
            } else if b == b'&' && i + 1 < len && bytes[i + 1] == b'&' {
                Some((2, ChainOp::And))
            } else if b == b'|' && i + 1 < len && bytes[i + 1] == b'|' {
                Some((2, ChainOp::Or))
            } else {
                None
            };

            if let Some((op_len, op)) = op_match {
                let piece = input[seg_start..i].trim();
                if !piece.is_empty() {
                    segments.push((next_op, String::from(piece)));
                }
                next_op = op;
                i += op_len;
                seg_start = i;
                continue;
            }

            i += 1;
        }

        let tail = input[seg_start..].trim();
        if !tail.is_empty() {
            segments.push((next_op, String::from(tail)));
        }

        Ok(segments)
    }

    fn expand_aliases(&self, tokens: Vec<Token>) -> Result<Vec<Token>, String> {
        self.expand_aliases_inner(tokens, 0, &[])
    }

    fn expand_aliases_inner(
        &self,
        tokens: Vec<Token>,
        depth: usize,
        blocked: &[String],
    ) -> Result<Vec<Token>, String> {
        if depth >= 8 {
            return Ok(tokens);
        }

        let mut out = Vec::with_capacity(tokens.len());
        let mut at_cmd_pos = true;

        for token in tokens {
            match token {
                Token::Word { text, quoted } => {
                    if at_cmd_pos && !quoted && !blocked.iter().any(|b| b == &text) {
                        if let Some(alias_body) = self.aliases.get(&text) {
                            let alias_tokens = self.tokenize(alias_body)?;
                            let mut next_blocked = blocked.to_vec();
                            next_blocked.push(text);
                            let expanded =
                                self.expand_aliases_inner(alias_tokens, depth + 1, &next_blocked)?;
                            for t in expanded {
                                at_cmd_pos = matches!(
                                    t,
                                    Token::Op(
                                        OpKind::Pipe | OpKind::Semi | OpKind::And | OpKind::Or
                                    )
                                );
                                out.push(t);
                            }
                            continue;
                        }
                    }
                    at_cmd_pos = false;
                    out.push(Token::Word { text, quoted });
                }
                Token::Op(op) => {
                    at_cmd_pos =
                        matches!(op, OpKind::Pipe | OpKind::Semi | OpKind::And | OpKind::Or);
                    out.push(Token::Op(op));
                }
            }
        }

        Ok(out)
    }

    fn tokenize(&self, input: &str) -> Result<Vec<Token>, String> {
        let bytes = input.as_bytes();
        let len = bytes.len();
        let mut i = 0;
        let mut tokens = Vec::new();

        while i < len {
            // Skip ASCII whitespace
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= len {
                break;
            }

            // Comment outside quotes at token boundary
            if bytes[i] == b'#' {
                while i < len && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }

            // Operators
            match bytes[i] {
                b'|' => {
                    if i + 1 < len && bytes[i + 1] == b'|' {
                        tokens.push(Token::Op(OpKind::Or));
                        i += 2;
                    } else {
                        tokens.push(Token::Op(OpKind::Pipe));
                        i += 1;
                    }
                    continue;
                }
                b';' => {
                    tokens.push(Token::Op(OpKind::Semi));
                    i += 1;
                    continue;
                }
                b'&' => {
                    if i + 1 < len && bytes[i + 1] == b'&' {
                        tokens.push(Token::Op(OpKind::And));
                        i += 2;
                        continue;
                    }
                    return Err(String::from(
                        "Syntax error: unexpected '&' (use '&&' for conditional chaining)",
                    ));
                }
                b'>' => {
                    if i + 1 < len && bytes[i + 1] == b'>' {
                        tokens.push(Token::Op(OpKind::RedirectAppend));
                        i += 2;
                    } else {
                        tokens.push(Token::Op(OpKind::RedirectOut));
                        i += 1;
                    }
                    continue;
                }
                b'<' => {
                    tokens.push(Token::Op(OpKind::RedirectIn));
                    i += 1;
                    continue;
                }
                _ => {}
            }

            // Word token (may combine unquoted, single-quoted, and double-quoted segments)
            let mut word = String::new();
            let mut quoted = false;
            let starts_with_tilde = bytes[i] == b'~';

            while i < len {
                let b = bytes[i];
                if b.is_ascii_whitespace() || matches!(b, b'|' | b';' | b'&' | b'>' | b'<') {
                    break;
                }

                match b {
                    b'\'' => {
                        quoted = true;
                        i += 1;
                        let start = i;
                        while i < len && bytes[i] != b'\'' {
                            i += 1;
                        }
                        if i >= len {
                            return Err(String::from("Syntax error: unclosed single quote"));
                        }
                        word.push_str(&input[start..i]);
                        i += 1;
                    }
                    b'"' => {
                        quoted = true;
                        i += 1;
                        while i < len && bytes[i] != b'"' {
                            if bytes[i] == b'\\' {
                                i += 1;
                                if i >= len {
                                    return Err(String::from(
                                        "Syntax error: unclosed double quote",
                                    ));
                                }
                                match bytes[i] {
                                    b'"' | b'\\' | b'$' => {
                                        word.push(bytes[i] as char);
                                        i += 1;
                                    }
                                    b'n' => {
                                        word.push('\n');
                                        i += 1;
                                    }
                                    b't' => {
                                        word.push('\t');
                                        i += 1;
                                    }
                                    b'r' => {
                                        word.push('\r');
                                        i += 1;
                                    }
                                    _ => {
                                        word.push('\\');
                                        let ch = next_char(input, i);
                                        word.push(ch);
                                        i += ch.len_utf8();
                                    }
                                }
                            } else if bytes[i] == b'$' {
                                i = self.expand_var(input, i, &mut word)?;
                            } else {
                                let ch = next_char(input, i);
                                word.push(ch);
                                i += ch.len_utf8();
                            }
                        }
                        if i >= len {
                            return Err(String::from("Syntax error: unclosed double quote"));
                        }
                        i += 1;
                    }
                    b'\\' => {
                        quoted = true;
                        i += 1;
                        if i >= len {
                            return Err(String::from("Syntax error: trailing backslash"));
                        }
                        let ch = next_char(input, i);
                        word.push(ch);
                        i += ch.len_utf8();
                    }
                    b'$' => {
                        i = self.expand_var(input, i, &mut word)?;
                    }
                    _ => {
                        let ch = next_char(input, i);
                        word.push(ch);
                        i += ch.len_utf8();
                    }
                }
            }

            if starts_with_tilde && !quoted {
                if word == "~" {
                    word = String::from(self.get_env("HOME").unwrap_or("/"));
                } else if let Some(rest) = word.strip_prefix("~/") {
                    let home = self.get_env("HOME").unwrap_or("/");
                    if home == "/" {
                        word = format!("/{}", rest);
                    } else {
                        word = format!("{}/{}", home.trim_end_matches('/'), rest);
                    }
                }
            }

            tokens.push(Token::Word { text: word, quoted });
        }

        Ok(tokens)
    }

    fn expand_var(
        &self,
        input: &str,
        dollar_idx: usize,
        out: &mut String,
    ) -> Result<usize, String> {
        let bytes = input.as_bytes();
        let len = bytes.len();
        let pos = dollar_idx + 1;

        if pos >= len {
            out.push('$');
            return Ok(pos);
        }

        if bytes[pos] == b'?' {
            out.push_str(&format!("{}", self.last_status));
            return Ok(pos + 1);
        }

        if bytes[pos] == b'{' {
            let name_start = pos + 1;
            let mut end = name_start;
            while end < len && bytes[end] != b'}' {
                end += 1;
            }
            if end >= len {
                return Err(String::from("Syntax error: unclosed '${' expansion"));
            }
            let name = &input[name_start..end];
            if name.is_empty() {
                return Err(String::from("Syntax error: empty variable name in '${}'"));
            }
            if name == "?" {
                out.push_str(&format!("{}", self.last_status));
            } else if is_valid_var_name(name) {
                if let Some(val) = self.get_env(name) {
                    out.push_str(val);
                }
            } else {
                return Err(format!("Syntax error: invalid variable name '{}'", name));
            }
            return Ok(end + 1);
        }

        if is_var_start(bytes[pos]) {
            let mut end = pos + 1;
            while end < len && is_var_continue(bytes[end]) {
                end += 1;
            }
            let name = &input[pos..end];
            if let Some(val) = self.get_env(name) {
                out.push_str(val);
            }
            return Ok(end);
        }

        out.push('$');
        Ok(pos)
    }
}

fn next_char(s: &str, byte_idx: usize) -> char {
    s[byte_idx..].chars().next().unwrap_or('\0')
}

fn is_var_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_var_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

pub fn is_valid_var_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    !bytes.is_empty() && is_var_start(bytes[0]) && bytes[1..].iter().all(|&b| is_var_continue(b))
}

fn op_name(op: OpKind) -> &'static str {
    match op {
        OpKind::Pipe => "|",
        OpKind::Semi => ";",
        OpKind::And => "&&",
        OpKind::Or => "||",
        OpKind::RedirectOut => ">",
        OpKind::RedirectAppend => ">>",
        OpKind::RedirectIn => "<",
    }
}

fn parse_chained_pipelines(tokens: &[Token]) -> Result<Vec<ChainedPipeline>, String> {
    let mut result = Vec::new();
    let mut start = 0;
    let mut next_op = ChainOp::Always;

    for idx in 0..tokens.len() {
        if let Token::Op(op @ (OpKind::Semi | OpKind::And | OpKind::Or)) = tokens[idx] {
            if idx == start {
                return Err(format!(
                    "Syntax error near unexpected token '{}'",
                    op_name(op)
                ));
            }
            let pipeline = parse_pipeline(&tokens[start..idx])?;
            result.push(ChainedPipeline {
                op: next_op,
                pipeline,
            });
            start = idx + 1;
            next_op = match op {
                OpKind::Semi => ChainOp::Always,
                OpKind::And => ChainOp::And,
                OpKind::Or => ChainOp::Or,
                _ => unreachable!(),
            };
        }
    }

    if start < tokens.len() {
        let pipeline = parse_pipeline(&tokens[start..])?;
        result.push(ChainedPipeline {
            op: next_op,
            pipeline,
        });
    } else if !matches!(next_op, ChainOp::Always) {
        let sym = match next_op {
            ChainOp::And => "&&",
            ChainOp::Or => "||",
            ChainOp::Always => ";",
        };
        return Err(format!("Syntax error: expected command after '{}'", sym));
    }

    Ok(result)
}

fn parse_pipeline(tokens: &[Token]) -> Result<Pipeline, String> {
    let mut commands = Vec::new();
    let mut start = 0;

    for idx in 0..tokens.len() {
        if let Token::Op(OpKind::Pipe) = tokens[idx] {
            if idx == start {
                return Err(String::from("Syntax error near unexpected token '|'"));
            }
            commands.push(parse_simple_command(&tokens[start..idx])?);
            start = idx + 1;
        }
    }

    if start >= tokens.len() {
        return Err(String::from("Syntax error: expected command after '|'"));
    }
    commands.push(parse_simple_command(&tokens[start..])?);

    Ok(Pipeline { commands })
}

fn parse_simple_command(tokens: &[Token]) -> Result<SimpleCommand, String> {
    let mut args = Vec::new();
    let mut stdin_file = None;
    let mut stdout_redirect = None;
    let mut i = 0;

    while i < tokens.len() {
        match &tokens[i] {
            Token::Word { text, .. } => {
                args.push(text.clone());
                i += 1;
            }
            Token::Op(op @ (OpKind::RedirectOut | OpKind::RedirectAppend | OpKind::RedirectIn)) => {
                if i + 1 >= tokens.len() {
                    return Err(format!(
                        "Syntax error: missing filename after '{}'",
                        op_name(*op)
                    ));
                }
                let target = match &tokens[i + 1] {
                    Token::Word { text, .. } => text.clone(),
                    Token::Op(next_op) => {
                        return Err(format!(
                            "Syntax error near unexpected token '{}'",
                            op_name(*next_op)
                        ));
                    }
                };
                match op {
                    OpKind::RedirectOut => {
                        stdout_redirect = Some((RedirectMode::Truncate, target));
                    }
                    OpKind::RedirectAppend => {
                        stdout_redirect = Some((RedirectMode::Append, target));
                    }
                    OpKind::RedirectIn => {
                        stdin_file = Some(target);
                    }
                    _ => unreachable!(),
                }
                i += 2;
            }
            Token::Op(other) => {
                return Err(format!(
                    "Syntax error near unexpected token '{}'",
                    op_name(*other)
                ));
            }
        }
    }

    if args.is_empty() {
        return Err(String::from(
            "Syntax error: missing command before redirection",
        ));
    }

    Ok(SimpleCommand {
        args,
        stdin_file,
        stdout_redirect,
    })
}
