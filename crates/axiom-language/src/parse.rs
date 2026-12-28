use super::*;

#[derive(Debug)]
pub struct Program(pub(crate) Vec<(Span, Op)>);

#[derive(Debug, Clone)]
pub(crate) enum Op {
    Literal(Number),
    Load(String),
    Call(String, usize),
    Bind(String, bool),
    Emit(String),
    Directive(String, Vec<String>, usize, bool),
}

#[derive(Clone, Copy)]
struct Token<'a> {
    span: Span,
    s: &'a str,
}

fn lex(src: &str) -> Result<Vec<Token<'_>>> {
    let b = src.as_bytes();
    let mut i = 0;
    let mut line = 1;
    let mut start = 0;
    let mut depth = 0usize;
    let mut tokens: Vec<Token<'_>> = Vec::new();
    while i < b.len() {
        let at = i;
        let col = i - start + 1;
        i += 1;
        match b[at] {
            b' ' | b'\r' | b'\t' => continue,
            b'#' => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            b'\n' => {
                line += 1;
                start = i;
                if depth > 0 || tokens.last().is_none_or(|t| t.s == "\n") {
                    continue;
                }
            }
            b'(' => depth += 1,
            b')' => depth = depth.saturating_sub(1),
            b'|' => {
                if tokens.last().is_some_and(|t| t.s == "\n") {
                    tokens.pop();
                }
            }
            b',' | b'=' | b'+' | b'-' | b'*' | b'/' => (),
            b'0'..=b'9' | b'.' => {
                while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
                    i += 1;
                }
                if i < b.len() && matches!(b[i], b'e' | b'E') {
                    i += 1;
                    if i < b.len() && matches!(b[i], b'+' | b'-') {
                        i += 1;
                    }
                    while i < b.len() && b[i].is_ascii_digit() {
                        i += 1;
                    }
                }
                while i < b.len() && b[i].is_ascii_alphabetic() {
                    i += 1;
                }
            }
            c if c.is_ascii_alphabetic() || c == b'_' => {
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                    i += 1;
                }
            }
            _ => {
                return Err(Span {
                    line,
                    column: col,
                    bytes: src[at..].chars().next().unwrap().len_utf8(),
                }
                .error("SYNTAX", "unexpected character"));
            }
        }
        let span = Span {
            line: line - usize::from(b[at] == b'\n'),
            column: col,
            bytes: i - at,
        };
        if tokens.len() >= 65536 {
            return Err(span.error("LIMIT", "maximum 65536 tokens"));
        }
        tokens.push(Token {
            span,
            s: &src[at..i],
        });
    }
    tokens.push(Token {
        span: Span {
            line,
            column: i - start + 1,
            bytes: 0,
        },
        s: "",
    });
    Ok(tokens)
}

struct Parser<'a> {
    tokens: Vec<Token<'a>>,
    i: usize,
    ops: Vec<(Span, Op)>,
}
impl<'a> Parser<'a> {
    fn peek(&self) -> Token<'a> {
        self.tokens[self.i]
    }
    fn eat(&mut self, s: &str) -> bool {
        if self.peek().s != s {
            return false;
        }
        self.i += 1;
        true
    }
    fn require(&mut self, s: &str) -> Result<()> {
        if self.eat(s) {
            Ok(())
        } else {
            Err(self.peek().span.error("SYNTAX", format!("expected '{s}'")))
        }
    }
    fn name(&mut self) -> Result<Token<'a>> {
        let t = self.peek();
        if !t
            .s
            .starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            || matches!(t.s, "emit" | "param")
        {
            return Err(t.span.error("SYNTAX", "expected an identifier"));
        }
        self.i += 1;
        Ok(t)
    }
    fn call(&mut self, t: Token<'a>, mut n: usize, depth: usize) -> Result<()> {
        self.require("(")?;
        if !self.eat(")") {
            loop {
                self.expr(0, depth + 1)?;
                n += 1;
                if self.eat(")") {
                    break;
                }
                self.require(",")?;
            }
        }
        self.ops.push((t.span, Op::Call(t.s.into(), n)));
        Ok(())
    }
    // Precedence climbing emits a flat postfix IR, including for long pipelines.
    fn expr(&mut self, min: u8, depth: usize) -> Result<()> {
        let t = self.peek();
        if depth > 48 {
            return Err(t.span.error("LIMIT", "expression nesting exceeds 48"));
        }
        if self.eat("-") {
            self.expr(4, depth + 1)?;
            self.ops.push((t.span, Op::Call("-".into(), 1)));
        } else if self.eat("(") {
            self.expr(0, depth + 1)?;
            self.require(")")?;
        } else if t.s.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
            self.i += 1;
            self.ops.push((
                t.span,
                Op::Literal(Number::parse(t.s).map_err(|e| t.span.error("NUMBER", e))?),
            ));
        } else {
            let id = self.name()?;
            if self.peek().s == "(" {
                self.call(id, 0, depth)?
            } else {
                self.ops.push((id.span, Op::Load(id.s.into())))
            }
        }
        loop {
            let op = self.peek();
            let rank = match op.s {
                "|" => 1,
                "+" | "-" => 2,
                "*" | "/" => 3,
                _ => break,
            };
            if rank < min {
                break;
            }
            self.i += 1;
            if op.s == "|" {
                let id = self.name()?;
                self.call(id, 1, depth)?;
            } else {
                self.expr(rank + 1, depth + 1)?;
                self.ops.push((op.span, Op::Call(op.s.into(), 2)));
            }
        }
        Ok(())
    }
}

mod assembly;
use assembly::Definition;

pub fn parse(src: &str) -> Result<Program> {
    if src.len() > MAX_BYTES {
        return Err(Span::START.error("LIMIT", "source exceeds 1 MiB"));
    }
    let mut p = Parser {
        tokens: lex(src)?,
        i: 0,
        ops: vec![],
    };
    let mut definitions = BTreeMap::<String, Definition>::new();
    let mut pending = None;
    let mut work = 0;
    while !p.peek().s.is_empty() {
        let start = p.peek().span;
        let before = p.ops.len();
        if p.peek().s == "assembly" && p.tokens[p.i + 1].s == "(" {
            p.i += 1;
            if pending.is_some() {
                return Err(start.error(
                    "ASSEMBLY",
                    "define templates separately, nest them using place",
                ));
            }
            p.require("(")?;
            let name = p.name()?;
            let mut params = vec![];
            while p.eat(",") {
                let t = p.name()?;
                if params.contains(&t.s) || t.s == "root" {
                    return Err(t
                        .span
                        .error("ASSEMBLY", "duplicate or reserved template parameter"));
                }
                params.push(t.s);
            }
            p.require(")")?;
            pending = Some((name, params, p.ops.len()));
        } else if p.peek().s == "end" && p.tokens[p.i + 1].s == "(" {
            p.i += 1;
            p.require("(")?;
            p.require(")")?;
            let (name, params, at) = pending
                .take()
                .ok_or_else(|| start.error("ASSEMBLY", "unexpected end()"))?;
            let body = p.ops.split_off(at);
            let definition = Definition::new(params, body, name.span)?;
            if definitions.insert(name.s.into(), definition).is_some() {
                return Err(name.span.error("ASSEMBLY", "duplicate template name"));
            }
        } else if p.peek().s == "place" && p.tokens[p.i + 1].s == "(" {
            p.i += 1;
            p.place(&definitions, start)?;
        } else if p.peek().s != "emit" && p.tokens[p.i + 1].s == "(" {
            let soft = p.eat("soft");
            if soft {
                p.require("(")?;
                p.expr(0, 0)?;
                p.require(")")?
            }
            let t = p.name()?;
            let count = match t.s {
                "finish" | "glass" | "wood" | "marble" | "stone" | "checker" => 0,
                "pin" | "ground" | "orient" => 1,
                "group" | "tag" | "anchor" | "inside" | "clearance" => 2,
                "part" | "gap" | "min_gap" | "max_gap" => 3,
                "mate" | "distance" | "midpoint" | "parallel" | "perpendicular" | "angle"
                | "concentric" => 4,
                "align" | "hinge" => 5,
                _ => {
                    return Err(t
                        .span
                        .error("SYNTAX", format!("unknown scene directive '{}'", t.s)));
                }
            };
            p.require("(")?;
            let mut names = vec![];
            for i in 0..count {
                if i != 0 {
                    p.require(",")?
                }
                names.push(p.name()?.s.into());
            }
            let mut n = usize::from(soft);
            if count == 0 {
                p.expr(0, 0)?;
                n += 1;
            }
            while p.eat(",") {
                p.expr(0, 0)?;
                n += 1;
            }
            p.require(")")?;
            p.ops
                .push((t.span, Op::Directive(t.s.into(), names, n, soft)));
        } else if p.eat("emit") {
            p.require("(")?;
            loop {
                let t = p.name()?;
                p.ops.push((t.span, Op::Emit(t.s.into())));
                if p.eat(")") {
                    break;
                }
                p.require(",")?;
            }
        } else {
            let param = p.eat("param");
            let id = p.name()?;
            p.require("=")?;
            p.expr(0, 0)?;
            p.ops.push((id.span, Op::Bind(id.s.into(), param)));
        }
        work += p.ops.len().saturating_sub(before);
        if work > 65536 {
            return Err(start.error("LIMIT", "expanded program exceeds 65536 instructions"));
        }
        if !p.peek().s.is_empty() && !p.eat("\n") {
            return Err(p.peek().span.error("SYNTAX", "expected end of line"));
        }
    }
    if let Some((name, _, _)) = pending {
        return Err(name.span.error("ASSEMBLY", "missing end()"));
    }
    Ok(Program(p.ops))
}
