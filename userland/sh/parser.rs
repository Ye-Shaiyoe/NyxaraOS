//! Zero-allocation shell command parser for `/bin/nsh`.
//! Supports quotes, backslash escapes, `$VAR` / `${VAR}` / `$?` expansion,
//! aliases, pipelines (`|`), redirections (`<`, `>`, `>>`), and chaining (`;`, `&&`, `||`).

use crate::state::ShellEnv;

pub const MAX_CHAINS: usize = 16;
pub const MAX_PIPE_CMDS: usize = 6;
pub const MAX_CMD_ARGS: usize = 24;
pub const MAX_STR_ARENA: usize = 2048;

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum ChainOp {
    Always,
    And,
    Or,
}

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum RedirectMode {
    Truncate,
    Append,
}

#[derive(Copy, Clone)]
pub struct Span {
    pub start: u16,
    pub len: u16,
}

impl Span {
    pub const EMPTY: Self = Self { start: 0, len: 0 };

    pub fn as_str<'a>(self, arena: &'a [u8]) -> &'a str {
        let s = self.start as usize;
        let e = s + self.len as usize;
        core::str::from_utf8(&arena[s..e]).unwrap_or("")
    }
}

#[derive(Copy, Clone)]
pub struct SimpleCmd {
    pub argc: usize,
    pub args: [Span; MAX_CMD_ARGS],
    pub stdin_file: Option<Span>,
    pub stdout_file: Option<(RedirectMode, Span)>,
}

impl SimpleCmd {
    pub const fn empty() -> Self {
        Self {
            argc: 0,
            args: [Span::EMPTY; MAX_CMD_ARGS],
            stdin_file: None,
            stdout_file: None,
        }
    }
}

pub struct Pipeline {
    pub op: ChainOp,
    pub count: usize,
    pub cmds: [SimpleCmd; MAX_PIPE_CMDS],
    pub arena: [u8; MAX_STR_ARENA],
    pub arena_len: usize,
}

impl Pipeline {
    pub const fn empty() -> Self {
        Self {
            op: ChainOp::Always,
            count: 0,
            cmds: [SimpleCmd::empty(); MAX_PIPE_CMDS],
            arena: [0; MAX_STR_ARENA],
            arena_len: 0,
        }
    }

    pub fn reset(&mut self, op: ChainOp) {
        self.op = op;
        self.count = 0;
        self.arena_len = 0;
        for c in &mut self.cmds {
            *c = SimpleCmd::empty();
        }
    }

    fn push_span(&mut self, bytes: &[u8]) -> Result<Span, &'static str> {
        if self.arena_len + bytes.len() > MAX_STR_ARENA {
            return Err("command line too long");
        }
        let start = self.arena_len;
        self.arena[start..start + bytes.len()].copy_from_slice(bytes);
        self.arena_len += bytes.len();
        Ok(Span {
            start: start as u16,
            len: bytes.len() as u16,
        })
    }
}

#[derive(Copy, Clone)]
pub struct ChainSegment {
    pub op: ChainOp,
    pub start: usize,
    pub end: usize,
}

/// Split a command line on top-level `;`, `&&`, and `||` outside quotes.
pub fn split_chains(input: &[u8], out: &mut [ChainSegment; MAX_CHAINS]) -> Result<usize, &'static str> {
    let mut count = 0usize;
    let mut seg_start = 0usize;
    let mut cur_op = ChainOp::Always;
    let mut i = 0usize;
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;

    while i < input.len() {
        let b = input[i];
        if escaped {
            escaped = false;
            i += 1;
            continue;
        }
        if !in_single && b == b'\\' {
            escaped = true;
            i += 1;
            continue;
        }
        if !in_double && b == b'\'' {
            in_single = !in_single;
            i += 1;
            continue;
        }
        if !in_single && b == b'"' {
            in_double = !in_double;
            i += 1;
            continue;
        }
        if !in_single && !in_double {
            let next_op = if b == b';' {
                Some((ChainOp::Always, 1))
            } else if b == b'&' && input.get(i + 1) == Some(&b'&') {
                Some((ChainOp::And, 2))
            } else if b == b'|' && input.get(i + 1) == Some(&b'|') {
                Some((ChainOp::Or, 2))
            } else {
                None
            };
            if let Some((op, width)) = next_op {
                let seg = trim_ascii(&input[seg_start..i]);
                if !seg.is_empty() {
                    if count >= MAX_CHAINS {
                        return Err("too many chained commands");
                    }
                    out[count] = ChainSegment {
                        op: cur_op,
                        start: seg_start,
                        end: i,
                    };
                    count += 1;
                }
                cur_op = op;
                i += width;
                seg_start = i;
                continue;
            }
        }
        i += 1;
    }

    if in_single || in_double {
        return Err("unterminated quote");
    }
    if escaped {
        return Err("trailing backslash");
    }

    let tail = trim_ascii(&input[seg_start..]);
    if !tail.is_empty() {
        if count >= MAX_CHAINS {
            return Err("too many chained commands");
        }
        out[count] = ChainSegment {
            op: cur_op,
            start: seg_start,
            end: input.len(),
        };
        count += 1;
    }
    Ok(count)
}

fn trim_ascii(mut s: &[u8]) -> &[u8] {
    while let Some(&first) = s.first() {
        if first == b' ' || first == b'\t' || first == b'\r' || first == b'\n' {
            s = &s[1..];
        } else {
            break;
        }
    }
    while let Some(&last) = s.last() {
        if last == b' ' || last == b'\t' || last == b'\r' || last == b'\n' {
            s = &s[..s.len() - 1];
        } else {
            break;
        }
    }
    s
}

fn push_i32(val: i32, out: &mut [u8], len: &mut usize) {
    let mut num = if val < 0 {
        if *len < out.len() {
            out[*len] = b'-';
            *len += 1;
        }
        val.wrapping_neg() as u32
    } else {
        val as u32
    };
    let mut tmp = [0u8; 12];
    let mut tlen = 0usize;
    if num == 0 {
        tmp[0] = b'0';
        tlen = 1;
    } else {
        while num > 0 {
            tmp[tlen] = b'0' + (num % 10) as u8;
            tlen += 1;
            num /= 10;
        }
    }
    for j in (0..tlen).rev() {
        if *len < out.len() {
            out[*len] = tmp[j];
            *len += 1;
        }
    }
}

fn expand_var(input: &[u8], i: &mut usize, env: &ShellEnv, out: &mut [u8], len: &mut usize) {
    // *i points right after '$'
    if *i >= input.len() {
        if *len < out.len() {
            out[*len] = b'$';
            *len += 1;
        }
        return;
    }
    let b = input[*i];
    if b == b'?' {
        *i += 1;
        push_i32(env.last_status, out, len);
        return;
    }
    if b == b'{' {
        *i += 1;
        let start = *i;
        while *i < input.len() && input[*i] != b'}' {
            *i += 1;
        }
        let name = core::str::from_utf8(&input[start..*i]).unwrap_or("");
        if *i < input.len() && input[*i] == b'}' {
            *i += 1;
        }
        if name == "?" {
            push_i32(env.last_status, out, len);
        } else if let Some(val) = env.get_env(name) {
            let vb = val.as_bytes();
            let n = vb.len().min(out.len().saturating_sub(*len));
            out[*len..*len + n].copy_from_slice(&vb[..n]);
            *len += n;
        }
        return;
    }
    if b.is_ascii_alphabetic() || b == b'_' {
        let start = *i;
        while *i < input.len()
            && (input[*i].is_ascii_alphanumeric() || input[*i] == b'_')
        {
            *i += 1;
        }
        let name = core::str::from_utf8(&input[start..*i]).unwrap_or("");
        if let Some(val) = env.get_env(name) {
            let vb = val.as_bytes();
            let n = vb.len().min(out.len().saturating_sub(*len));
            out[*len..*len + n].copy_from_slice(&vb[..n]);
            *len += n;
        }
        return;
    }
    if *len < out.len() {
        out[*len] = b'$';
        *len += 1;
    }
}

/// Expand a single leading alias (if unquoted) into `scratch`.
fn maybe_expand_alias<'a>(
    input: &'a [u8],
    env: &ShellEnv,
    scratch: &'a mut [u8; 512],
) -> &'a [u8] {
    let trimmed = trim_ascii(input);
    if trimmed.is_empty() {
        return trimmed;
    }
    // Skip if first char is quoted/escaped
    if trimmed[0] == b'\'' || trimmed[0] == b'"' || trimmed[0] == b'\\' {
        return trimmed;
    }
    let mut end = 0usize;
    while end < trimmed.len()
        && !trimmed[end].is_ascii_whitespace()
        && !matches!(trimmed[end], b'|' | b'<' | b'>')
    {
        end += 1;
    }
    let word = core::str::from_utf8(&trimmed[..end]).unwrap_or("");
    let Some(expansion) = env.get_alias(word) else {
        return trimmed;
    };
    let eb = expansion.as_bytes();
    let rest = &trimmed[end..];
    if eb.len() + rest.len() > scratch.len() {
        return trimmed;
    }
    scratch[..eb.len()].copy_from_slice(eb);
    scratch[eb.len()..eb.len() + rest.len()].copy_from_slice(rest);
    &scratch[..eb.len() + rest.len()]
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum TokKind {
    Word,
    Pipe,
    RedirIn,
    RedirOut,
    RedirAppend,
}

fn next_token(
    input: &[u8],
    pos: &mut usize,
    env: &ShellEnv,
    word_buf: &mut [u8; 512],
) -> Result<Option<(TokKind, usize)>, &'static str> {
    while *pos < input.len() && input[*pos].is_ascii_whitespace() {
        *pos += 1;
    }
    if *pos >= input.len() {
        return Ok(None);
    }
    let b = input[*pos];
    if b == b'|' {
        *pos += 1;
        return Ok(Some((TokKind::Pipe, 0)));
    }
    if b == b'<' {
        *pos += 1;
        return Ok(Some((TokKind::RedirIn, 0)));
    }
    if b == b'>' {
        if input.get(*pos + 1) == Some(&b'>') {
            *pos += 2;
            return Ok(Some((TokKind::RedirAppend, 0)));
        }
        *pos += 1;
        return Ok(Some((TokKind::RedirOut, 0)));
    }

    let mut wlen = 0usize;
    let mut in_single = false;
    let mut in_double = false;
    while *pos < input.len() {
        let c = input[*pos];
        if in_single {
            if c == b'\'' {
                in_single = false;
                *pos += 1;
            } else {
                if wlen < word_buf.len() {
                    word_buf[wlen] = c;
                    wlen += 1;
                }
                *pos += 1;
            }
            continue;
        }
        if in_double {
            if c == b'"' {
                in_double = false;
                *pos += 1;
            } else if c == b'\\' && *pos + 1 < input.len() {
                let next = input[*pos + 1];
                if matches!(next, b'"' | b'\\' | b'$') {
                    if wlen < word_buf.len() {
                        word_buf[wlen] = next;
                        wlen += 1;
                    }
                    *pos += 2;
                } else {
                    if wlen < word_buf.len() {
                        word_buf[wlen] = c;
                        wlen += 1;
                    }
                    *pos += 1;
                }
            } else if c == b'$' {
                *pos += 1;
                expand_var(input, pos, env, word_buf, &mut wlen);
            } else {
                if wlen < word_buf.len() {
                    word_buf[wlen] = c;
                    wlen += 1;
                }
                *pos += 1;
            }
            continue;
        }

        if c.is_ascii_whitespace() || matches!(c, b'|' | b'<' | b'>') {
            break;
        }
        if c == b'\'' {
            in_single = true;
            *pos += 1;
        } else if c == b'"' {
            in_double = true;
            *pos += 1;
        } else if c == b'\\' {
            *pos += 1;
            if *pos >= input.len() {
                return Err("trailing backslash");
            }
            if wlen < word_buf.len() {
                word_buf[wlen] = input[*pos];
                wlen += 1;
            }
            *pos += 1;
        } else if c == b'$' {
            *pos += 1;
            expand_var(input, pos, env, word_buf, &mut wlen);
        } else {
            if wlen < word_buf.len() {
                word_buf[wlen] = c;
                wlen += 1;
            }
            *pos += 1;
        }
    }
    if in_single || in_double {
        return Err("unterminated quote");
    }
    Ok(Some((TokKind::Word, wlen)))
}

/// Parse one chained segment into a `Pipeline` (splitting on `|`).
pub fn parse_pipeline(
    segment: &[u8],
    op: ChainOp,
    env: &ShellEnv,
    out: &mut Pipeline,
) -> Result<(), &'static str> {
    out.reset(op);
    let mut alias_buf = [0u8; 512];
    let src = maybe_expand_alias(segment, env, &mut alias_buf);
    if trim_ascii(src).is_empty() {
        return Ok(());
    }

    let mut pos = 0usize;
    let mut word_buf = [0u8; 512];
    let mut cur = SimpleCmd::empty();
    let mut cmd_started = false;

    loop {
        let Some((kind, wlen)) = next_token(src, &mut pos, env, &mut word_buf)? else {
            break;
        };
        match kind {
            TokKind::Word => {
                if cur.argc >= MAX_CMD_ARGS {
                    return Err("too many arguments");
                }
                let span = out.push_span(&word_buf[..wlen])?;
                cur.args[cur.argc] = span;
                cur.argc += 1;
                cmd_started = true;
            }
            TokKind::Pipe => {
                if !cmd_started {
                    return Err("unexpected '|'");
                }
                if out.count >= MAX_PIPE_CMDS {
                    return Err("pipeline too long");
                }
                out.cmds[out.count] = cur;
                out.count += 1;
                cur = SimpleCmd::empty();
                cmd_started = false;
            }
            TokKind::RedirIn => {
                let Some((TokKind::Word, flen)) = next_token(src, &mut pos, env, &mut word_buf)?
                else {
                    return Err("expected filename after '<'");
                };
                cur.stdin_file = Some(out.push_span(&word_buf[..flen])?);
                cmd_started = true;
            }
            TokKind::RedirOut | TokKind::RedirAppend => {
                let mode = if kind == TokKind::RedirOut {
                    RedirectMode::Truncate
                } else {
                    RedirectMode::Append
                };
                let Some((TokKind::Word, flen)) = next_token(src, &mut pos, env, &mut word_buf)?
                else {
                    return Err("expected filename after '>'");
                };
                cur.stdout_file = Some((mode, out.push_span(&word_buf[..flen])?));
                cmd_started = true;
            }
        }
    }

    if cmd_started {
        if out.count >= MAX_PIPE_CMDS {
            return Err("pipeline too long");
        }
        out.cmds[out.count] = cur;
        out.count += 1;
    } else if out.count > 0 {
        return Err("trailing '|'");
    }

    Ok(())
}
