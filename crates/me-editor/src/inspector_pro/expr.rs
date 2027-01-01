//! Unity-parity + surpassing math expression evaluator for Inspector numeric fields.
//!
//! Supports standard arithmetic with precedence and right-associative `^`,
//! relative assignment shorthands (`+=`, `-=`, `*=`, `/=`), math constants and
//! functions, multi-select distributions (`L(a, b)`, `R(a, b)`), and selection
//! variables (`i`/`index`, `n`/`count`, `x`/`cur`).

const MAX_TOKENS: usize = 256;
const MAX_DEPTH: usize = 32;

/// Evaluation context for a single entity/field in a selection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EvalContext {
    pub current: f32,
    pub index: usize,
    pub count: usize,
    pub seed: u64,
}

impl Default for EvalContext {
    fn default() -> Self {
        Self { current: 0.0, index: 0, count: 1, seed: 0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum RelOp { Add, Sub, Mul, Div }

#[derive(Clone, Debug, PartialEq)]
enum Token { Num(f64), Ident(String), Plus, Minus, Star, Slash, Percent, Caret, LParen, RParen, Comma }

/// Evaluate `input` against `ctx`. Returns `None` on syntax error, safety-limit
/// violation, division by zero, or non-finite result.
pub fn eval_expr(input: &str, ctx: EvalContext) -> Option<f32> {
    let trimmed = input.trim();
    if trimmed.is_empty() { return None; }
    let (rel_op, rhs) = strip_relative_prefix(trimmed);
    let rhs = rhs.trim();
    if rhs.is_empty() || (rel_op.is_some() && !ctx.current.is_finite()) { return None; }
    let tokens = tokenize(rhs)?;
    if tokens.is_empty() { return None; }
    let mut parser = Parser { tokens: &tokens, pos: 0, depth: 0, ctx, rng_ordinal: 0 };
    let val = parser.parse_additive()?;
    if parser.pos != tokens.len() || !val.is_finite() { return None; }
    let out = match rel_op {
        None => val,
        Some(RelOp::Add) => (ctx.current as f64) + val,
        Some(RelOp::Sub) => (ctx.current as f64) - val,
        Some(RelOp::Mul) => (ctx.current as f64) * val,
        Some(RelOp::Div) => if val == 0.0 { return None; } else { (ctx.current as f64) / val },
    };
    let f = out as f32;
    (out.is_finite() && f.is_finite()).then_some(f)
}

/// Returns `true` if `input` is syntactically valid without rejecting runtime-variable
/// expressions due to arbitrary probe values (e.g. `1 / (x - 1)` or `1 / i`).
pub fn is_valid_expr(input: &str) -> bool {
    validate_syntax(input)
}

#[derive(Clone, Copy, Debug)]
enum SynVal {
    Const(f64),
    Dynamic,
}

/// Validate expression syntax, symbols, function arities, safety limits, and
/// constant-only domain/division-by-zero errors without evaluating variables.
pub fn validate_syntax(input: &str) -> bool {
    let trimmed = input.trim();
    if trimmed.is_empty() { return false; }
    let (rel_op, rhs) = strip_relative_prefix(trimmed);
    let rhs = rhs.trim();
    if rhs.is_empty() { return false; }
    let Some(tokens) = tokenize(rhs) else { return false };
    if tokens.is_empty() { return false; }
    let mut checker = SyntaxChecker { tokens: &tokens, pos: 0, depth: 0 };
    let Some(val) = checker.parse_additive() else { return false };
    if checker.pos != tokens.len() { return false; }
    if matches!((rel_op, val), (Some(RelOp::Div), SynVal::Const(v)) if v == 0.0) {
        return false;
    }
    true
}

struct SyntaxChecker<'a> {
    tokens: &'a [Token],
    pos: usize,
    depth: usize,
}

impl SyntaxChecker<'_> {
    fn peek(&self) -> Option<&Token> { self.tokens.get(self.pos) }
    fn bump(&mut self) -> Option<&Token> {
        let tok = self.tokens.get(self.pos)?;
        self.pos += 1;
        Some(tok)
    }
    fn enter(&mut self) -> Option<()> { self.depth += 1; (self.depth <= MAX_DEPTH).then_some(()) }
    fn leave(&mut self) { self.depth = self.depth.saturating_sub(1); }

    fn parse_additive(&mut self) -> Option<SynVal> {
        let mut left = self.parse_multiplicative()?;
        while let Some(op) = self.peek() {
            match op {
                Token::Plus => {
                    self.bump();
                    let right = self.parse_multiplicative()?;
                    left = match (left, right) {
                        (SynVal::Const(a), SynVal::Const(b)) => {
                            let r = a + b;
                            r.is_finite().then_some(SynVal::Const(r))?
                        }
                        _ => SynVal::Dynamic,
                    };
                }
                Token::Minus => {
                    self.bump();
                    let right = self.parse_multiplicative()?;
                    left = match (left, right) {
                        (SynVal::Const(a), SynVal::Const(b)) => {
                            let r = a - b;
                            r.is_finite().then_some(SynVal::Const(r))?
                        }
                        _ => SynVal::Dynamic,
                    };
                }
                _ => break,
            }
        }
        Some(left)
    }

    fn parse_multiplicative(&mut self) -> Option<SynVal> {
        let mut left = self.parse_unary()?;
        while let Some(op) = self.peek() {
            match op {
                Token::Star => {
                    self.bump();
                    let right = self.parse_unary()?;
                    left = match (left, right) {
                        (SynVal::Const(a), SynVal::Const(b)) => {
                            let r = a * b;
                            r.is_finite().then_some(SynVal::Const(r))?
                        }
                        _ => SynVal::Dynamic,
                    };
                }
                Token::Slash => {
                    self.bump();
                    let right = self.parse_unary()?;
                    if matches!(right, SynVal::Const(r) if r == 0.0) { return None; }
                    left = match (left, right) {
                        (SynVal::Const(a), SynVal::Const(b)) => {
                            let r = a / b;
                            r.is_finite().then_some(SynVal::Const(r))?
                        }
                        _ => SynVal::Dynamic,
                    };
                }
                Token::Percent => {
                    self.bump();
                    let right = self.parse_unary()?;
                    if matches!(right, SynVal::Const(r) if r == 0.0) { return None; }
                    left = match (left, right) {
                        (SynVal::Const(a), SynVal::Const(b)) => {
                            let r = a % b;
                            r.is_finite().then_some(SynVal::Const(r))?
                        }
                        _ => SynVal::Dynamic,
                    };
                }
                _ => break,
            }
        }
        Some(left)
    }

    fn parse_unary(&mut self) -> Option<SynVal> {
        match self.peek() {
            Some(Token::Plus) => { self.bump(); self.enter()?; let v = self.parse_unary(); self.leave(); v }
            Some(Token::Minus) => {
                self.bump();
                self.enter()?;
                let v = self.parse_unary().map(|x| match x {
                    SynVal::Const(c) => SynVal::Const(-c),
                    SynVal::Dynamic => SynVal::Dynamic,
                });
                self.leave();
                v
            }
            _ => self.parse_power(),
        }
    }

    fn parse_power(&mut self) -> Option<SynVal> {
        let base = self.parse_primary()?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.bump();
            self.enter()?;
            let exp = self.parse_unary();
            self.leave();
            let exp = exp?;
            return match (base, exp) {
                (SynVal::Const(a), SynVal::Const(b)) => {
                    let r = a.powf(b);
                    r.is_finite().then_some(SynVal::Const(r))
                }
                _ => Some(SynVal::Dynamic),
            };
        }
        Some(base)
    }

    fn parse_primary(&mut self) -> Option<SynVal> {
        let tok = self.bump()?.clone();
        match tok {
            Token::Num(n) => Some(SynVal::Const(n)),
            Token::LParen => {
                self.enter()?;
                let val = self.parse_additive();
                self.leave();
                let val = val?;
                matches!(self.bump(), Some(Token::RParen)).then_some(val)
            }
            Token::Ident(name) => {
                if !matches!(self.peek(), Some(Token::LParen)) {
                    return match name.to_ascii_lowercase().as_str() {
                        "pi" => Some(SynVal::Const(std::f64::consts::PI)),
                        "tau" => Some(SynVal::Const(std::f64::consts::TAU)),
                        "e" => Some(SynVal::Const(std::f64::consts::E)),
                        "phi" => Some(SynVal::Const(1.618_033_988_749_895)),
                        "deg2rad" => Some(SynVal::Const(std::f64::consts::PI / 180.0)),
                        "rad2deg" => Some(SynVal::Const(180.0 / std::f64::consts::PI)),
                        "i" | "index" | "n" | "count" | "x" | "cur" => Some(SynVal::Dynamic),
                        _ => None,
                    };
                }
                self.bump();
                let mut args = Vec::new();
                if matches!(self.peek(), Some(Token::RParen)) {
                    self.bump();
                } else {
                    self.enter()?;
                    let ok = loop {
                        let Some(arg) = self.parse_additive() else { break false };
                        args.push(arg);
                        match self.peek() {
                            Some(Token::Comma) => { self.bump(); }
                            Some(Token::RParen) => { self.bump(); break true; }
                            _ => break false,
                        }
                    };
                    self.leave();
                    if !ok { return None; }
                }
                let lower = name.to_ascii_lowercase();
                let arity = match lower.as_str() {
                    "sin" | "cos" | "tan" | "asin" | "acos" | "atan"
                    | "sqrt" | "abs" | "floor" | "ceil" | "round" | "deg" | "rad" => 1,
                    "min" | "max" | "pow" | "l" | "r" => 2,
                    "clamp" | "lerp" => 3,
                    _ => return None,
                };
                if args.len() != arity { return None; }
                if matches!(lower.as_str(), "l" | "r") {
                    return Some(SynVal::Dynamic);
                }
                if args.iter().all(|v| matches!(v, SynVal::Const(_))) {
                    let vals: Vec<f64> = args.into_iter().filter_map(|v| match v {
                        SynVal::Const(c) => Some(c),
                        SynVal::Dynamic => None,
                    }).collect();
                    let mut dummy = Parser { tokens: &[], pos: 0, depth: 0, ctx: EvalContext::default(), rng_ordinal: 0 };
                    return dummy.eval_func(&lower, &vals).map(SynVal::Const);
                }
                Some(SynVal::Dynamic)
            }
            _ => None,
        }
    }
}

/// Returns `true` when the expression uses `L(...)`, `R(...)`, `i`/`index`,
/// `n`/`count`, or relative operators (`+=`, `-=`, `*=`, `/=`).
#[cfg(test)]
pub fn is_multi_distribution(input: &str) -> bool {
    let trimmed = input.trim();
    if trimmed.is_empty() { return false; }
    let (rel_op, rhs) = strip_relative_prefix(trimmed);
    if rel_op.is_some() { return true; }
    let Some(tokens) = tokenize(rhs.trim()) else { return false };
    tokens.iter().enumerate().any(|(idx, tok)| match tok {
        Token::Ident(name) => {
            let lower = name.to_ascii_lowercase();
            let is_call = matches!(tokens.get(idx + 1), Some(Token::LParen));
            (is_call && matches!(lower.as_str(), "l" | "r"))
                || (!is_call && matches!(lower.as_str(), "i" | "index" | "n" | "count"))
        }
        _ => false,
    })
}

fn strip_relative_prefix(s: &str) -> (Option<RelOp>, &str) {
    if let Some(r) = s.strip_prefix("+=") { (Some(RelOp::Add), r) }
    else if let Some(r) = s.strip_prefix("-=") { (Some(RelOp::Sub), r) }
    else if let Some(r) = s.strip_prefix("*=") { (Some(RelOp::Mul), r) }
    else if let Some(r) = s.strip_prefix("/=") { (Some(RelOp::Div), r) }
    else { (None, s) }
}

fn tokenize(input: &str) -> Option<Vec<Token>> {
    let bytes = input.as_bytes();
    let mut i = 0;
    let mut tokens = Vec::new();
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() { i += 1; continue; }
        if tokens.len() >= MAX_TOKENS { return None; }
        let tok = match b {
            b'+' => { i += 1; Token::Plus }
            b'-' => { i += 1; Token::Minus }
            b'*' => { i += 1; Token::Star }
            b'/' => { i += 1; Token::Slash }
            b'%' => { i += 1; Token::Percent }
            b'^' => { i += 1; Token::Caret }
            b'(' => { i += 1; Token::LParen }
            b')' => { i += 1; Token::RParen }
            b',' => { i += 1; Token::Comma }
            b'0'..=b'9' | b'.' => {
                let start = i;
                let mut seen_dot = false;
                while i < bytes.len() {
                    match bytes[i] {
                        b'0'..=b'9' => i += 1,
                        b'.' if !seen_dot => { seen_dot = true; i += 1; }
                        _ => break,
                    }
                }
                if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
                    i += 1;
                    if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') { i += 1; }
                    let digits_start = i;
                    while i < bytes.len() && bytes[i].is_ascii_digit() { i += 1; }
                    if i == digits_start { return None; }
                }
                let slice = &input[start..i];
                if slice == "." { return None; }
                let num = slice.parse::<f64>().ok()?;
                if !num.is_finite() { return None; }
                Token::Num(num)
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                let start = i;
                i += 1;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') { i += 1; }
                Token::Ident(input[start..i].to_owned())
            }
            _ => return None,
        };
        tokens.push(tok);
    }
    Some(tokens)
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    depth: usize,
    ctx: EvalContext,
    rng_ordinal: u64,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Token> { self.tokens.get(self.pos) }
    fn bump(&mut self) -> Option<&Token> {
        let tok = self.tokens.get(self.pos)?;
        self.pos += 1;
        Some(tok)
    }
    fn enter(&mut self) -> Option<()> { self.depth += 1; (self.depth <= MAX_DEPTH).then_some(()) }
    fn leave(&mut self) { self.depth = self.depth.saturating_sub(1); }

    fn parse_additive(&mut self) -> Option<f64> {
        let mut left = self.parse_multiplicative()?;
        while let Some(op) = self.peek() {
            match op {
                Token::Plus => { self.bump(); left += self.parse_multiplicative()?; }
                Token::Minus => { self.bump(); left -= self.parse_multiplicative()?; }
                _ => break,
            }
            if !left.is_finite() { return None; }
        }
        Some(left)
    }

    fn parse_multiplicative(&mut self) -> Option<f64> {
        let mut left = self.parse_unary()?;
        while let Some(op) = self.peek() {
            match op {
                Token::Star => { self.bump(); left *= self.parse_unary()?; }
                Token::Slash => {
                    self.bump();
                    let r = self.parse_unary()?;
                    if r == 0.0 { return None; }
                    left /= r;
                }
                Token::Percent => {
                    self.bump();
                    let r = self.parse_unary()?;
                    if r == 0.0 { return None; }
                    left %= r;
                }
                _ => break,
            }
            if !left.is_finite() { return None; }
        }
        Some(left)
    }

    fn parse_unary(&mut self) -> Option<f64> {
        match self.peek() {
            Some(Token::Plus) => { self.bump(); self.enter()?; let v = self.parse_unary(); self.leave(); v }
            Some(Token::Minus) => { self.bump(); self.enter()?; let v = self.parse_unary().map(|x| -x); self.leave(); v }
            _ => self.parse_power(),
        }
    }

    fn parse_power(&mut self) -> Option<f64> {
        let base = self.parse_primary()?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.bump();
            self.enter()?;
            let exp = self.parse_unary();
            self.leave();
            let res = base.powf(exp?);
            return res.is_finite().then_some(res);
        }
        Some(base)
    }

    fn parse_primary(&mut self) -> Option<f64> {
        let tok = self.bump()?.clone();
        match tok {
            Token::Num(n) => Some(n),
            Token::LParen => {
                self.enter()?;
                let val = self.parse_additive();
                self.leave();
                let val = val?;
                matches!(self.bump(), Some(Token::RParen)).then_some(val)
            }
            Token::Ident(name) => {
                if !matches!(self.peek(), Some(Token::LParen)) {
                    return self.eval_symbol(&name);
                }
                self.bump();
                let mut args = Vec::new();
                if matches!(self.peek(), Some(Token::RParen)) {
                    self.bump();
                } else {
                    self.enter()?;
                    let ok = loop {
                        let Some(arg) = self.parse_additive() else { break false };
                        args.push(arg);
                        match self.peek() {
                            Some(Token::Comma) => { self.bump(); }
                            Some(Token::RParen) => { self.bump(); break true; }
                            _ => break false,
                        }
                    };
                    self.leave();
                    if !ok { return None; }
                }
                self.eval_func(&name, &args)
            }
            _ => None,
        }
    }

    fn eval_symbol(&self, name: &str) -> Option<f64> {
        match name.to_ascii_lowercase().as_str() {
            "pi" => Some(std::f64::consts::PI),
            "tau" => Some(std::f64::consts::TAU),
            "e" => Some(std::f64::consts::E),
            "phi" => Some(1.618_033_988_749_895),
            "deg2rad" => Some(std::f64::consts::PI / 180.0),
            "rad2deg" => Some(180.0 / std::f64::consts::PI),
            "i" | "index" => Some(self.ctx.index as f64),
            "n" | "count" => Some(self.ctx.count as f64),
            "x" | "cur" => self.ctx.current.is_finite().then_some(self.ctx.current as f64),
            _ => None,
        }
    }

    fn eval_func(&mut self, name: &str, args: &[f64]) -> Option<f64> {
        let val = match (name.to_ascii_lowercase().as_str(), args) {
            ("sin", [a]) => a.sin(),
            ("cos", [a]) => a.cos(),
            ("tan", [a]) => a.tan(),
            ("asin", [a]) => a.asin(),
            ("acos", [a]) => a.acos(),
            ("atan", [a]) => a.atan(),
            ("sqrt", [a]) => a.sqrt(),
            ("abs", [a]) => a.abs(),
            ("floor", [a]) => a.floor(),
            ("ceil", [a]) => a.ceil(),
            ("round", [a]) => a.round(),
            ("deg", [r]) => r.to_degrees(),
            ("rad", [d]) => d.to_radians(),
            ("min", [a, b]) => a.min(*b),
            ("max", [a, b]) => a.max(*b),
            ("pow", [a, b]) => a.powf(*b),
            ("clamp", [x, lo, hi]) if lo <= hi => x.clamp(*lo, *hi),
            ("lerp", [a, b, t]) => a + (b - a) * t,
            ("l", [a, b]) => if self.ctx.count <= 1 { *a } else {
                a + (b - a) * (self.ctx.index as f64 / (self.ctx.count - 1) as f64)
            },
            ("r", [a, b]) => {
                let ord = self.rng_ordinal;
                self.rng_ordinal = self.rng_ordinal.wrapping_add(1);
                let (lo, hi) = (a.min(*b), a.max(*b));
                lo + (hi - lo) * splitmix_unit(self.ctx.seed, self.ctx.index as u64, ord)
            }
            _ => return None,
        };
        val.is_finite().then_some(val)
    }
}

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

fn splitmix_unit(seed: u64, index: u64, ordinal: u64) -> f64 {
    let h = splitmix64(seed ^ splitmix64(index ^ splitmix64(ordinal)));
    ((h >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: Option<f32>, b: f32, eps: f32) {
        let v = a.unwrap_or_else(|| panic!("expected Some({b}), got None"));
        assert!((v - b).abs() <= eps, "expected {b} ± {eps}, got {v}");
    }

    #[test]
    fn arithmetic_precedence_and_parens() {
        let ctx = EvalContext::default();
        approx(eval_expr("1 + 2 * 3", ctx), 7.0, 1e-5);
        approx(eval_expr("(1 + 2) * 3", ctx), 9.0, 1e-5);
        approx(eval_expr("2 ^ 3 ^ 2", ctx), 512.0, 1e-3);
        approx(eval_expr("-2 ^ 2", ctx), -4.0, 1e-5);
        approx(eval_expr("(-2) ^ 2", ctx), 4.0, 1e-5);
        approx(eval_expr("2 ^ -3", ctx), 0.125, 1e-5);
        approx(eval_expr("10 % 3", ctx), 1.0, 1e-5);
        approx(eval_expr("--5 + +3", ctx), 8.0, 1e-5);
        approx(eval_expr(".5 + 1.5e1", ctx), 15.5, 1e-5);
    }

    #[test]
    fn relative_assignment_shorthands() {
        let ctx = EvalContext { current: 10.0, index: 0, count: 1, seed: 42 };
        approx(eval_expr("+= 360/8", ctx), 55.0, 1e-5);
        approx(eval_expr("-= 2.5 * 2", ctx), 5.0, 1e-5);
        approx(eval_expr("*= 1+0.5", ctx), 15.0, 1e-5);
        approx(eval_expr("/= 4", ctx), 2.5, 1e-5);
        assert_eq!(eval_expr("/= 0", ctx), None);
        assert_eq!(eval_expr("/= 2 - 2", ctx), None);
        assert_eq!(eval_expr("+= ", ctx), None);
    }

    #[test]
    fn constants_and_math_functions() {
        let ctx = EvalContext { current: 7.0, ..Default::default() };
        approx(eval_expr("PI", ctx), std::f32::consts::PI, 1e-5);
        approx(eval_expr("tau", ctx), std::f32::consts::TAU, 1e-5);
        approx(eval_expr("e", ctx), std::f32::consts::E, 1e-5);
        approx(eval_expr("phi", ctx), 1.618_034, 1e-5);
        approx(eval_expr("deg(pi)", ctx), 180.0, 1e-4);
        approx(eval_expr("rad(180)", ctx), std::f32::consts::PI, 1e-5);
        approx(eval_expr("180 * deg2rad", ctx), std::f32::consts::PI, 1e-5);
        approx(eval_expr("pi * rad2deg", ctx), 180.0, 1e-4);
        approx(eval_expr("sin(rad(30))", ctx), 0.5, 1e-5);
        approx(eval_expr("COS(0)", ctx), 1.0, 1e-5);
        approx(eval_expr("tan(0)", ctx), 0.0, 1e-5);
        approx(eval_expr("asin(1)", ctx), std::f32::consts::FRAC_PI_2, 1e-5);
        approx(eval_expr("acos(1)", ctx), 0.0, 1e-5);
        approx(eval_expr("atan(1)", ctx), std::f32::consts::FRAC_PI_4, 1e-5);
        approx(eval_expr("sqrt(16)", ctx), 4.0, 1e-5);
        approx(eval_expr("abs(-9)", ctx), 9.0, 1e-5);
        approx(eval_expr("floor(2.9)", ctx), 2.0, 1e-5);
        approx(eval_expr("ceil(2.1)", ctx), 3.0, 1e-5);
        approx(eval_expr("round(2.6)", ctx), 3.0, 1e-5);
        approx(eval_expr("min(5, -2)", ctx), -2.0, 1e-5);
        approx(eval_expr("max(5, -2)", ctx), 5.0, 1e-5);
        approx(eval_expr("clamp(12, 0, 10)", ctx), 10.0, 1e-5);
        approx(eval_expr("pow(3, 3)", ctx), 27.0, 1e-5);
        approx(eval_expr("lerp(10, 20, 0.25)", ctx), 12.5, 1e-5);
        approx(eval_expr("x + cur", ctx), 14.0, 1e-5);
    }

    #[test]
    fn linear_ramp_and_random_distributions() {
        let vals: Vec<f32> = (0..5)
            .map(|i| eval_expr("L(0, 10)", EvalContext { current: 0.0, index: i, count: 5, seed: 0 }).unwrap())
            .collect();
        assert_eq!(vals, vec![0.0, 2.5, 5.0, 7.5, 10.0]);
        approx(eval_expr("L(3, 9)", EvalContext { current: 0.0, index: 0, count: 1, seed: 0 }), 3.0, 1e-5);

        let a = eval_expr("R(0, 1)", EvalContext { current: 0.0, index: 2, count: 5, seed: 99 }).unwrap();
        let b = eval_expr("R(0, 1)", EvalContext { current: 0.0, index: 2, count: 5, seed: 99 }).unwrap();
        assert_eq!(a, b);
        for i in 0..32 {
            let v = eval_expr("R(5, -5)", EvalContext { current: 0.0, index: i, count: 32, seed: 123 }).unwrap();
            assert!(v.is_finite() && (-5.0..=5.0).contains(&v), "out of range: {v}");
        }
        let r0 = eval_expr("R(0, 1)", EvalContext { current: 0.0, index: 0, count: 1, seed: 7 }).unwrap();
        let rsum = eval_expr("R(0, 1) + R(0, 1)", EvalContext { current: 0.0, index: 0, count: 1, seed: 7 }).unwrap();
        assert!((rsum - 2.0 * r0).abs() > 1e-6);
    }

    #[test]
    fn circular_layout_and_multi_detection() {
        let xs: Vec<f32> = (0..4)
            .map(|i| eval_expr("cos(i * tau / n) * 5", EvalContext { current: 0.0, index: i, count: 4, seed: 0 }).unwrap())
            .collect();
        approx(Some(xs[0]), 5.0, 1e-4);
        approx(Some(xs[1]), 0.0, 1e-4);
        approx(Some(xs[2]), -5.0, 1e-4);
        approx(Some(xs[3]), 0.0, 1e-4);
        assert!(is_multi_distribution("L(0, 10)"));
        assert!(is_multi_distribution("r(-1, 1)"));
        assert!(is_multi_distribution("cos(i * tau / n) * 5"));
        assert!(is_multi_distribution("index * 2"));
        assert!(is_multi_distribution("+= 15"));
        assert!(!is_multi_distribution("1 + 2 * 3"));
        assert!(!is_multi_distribution("sin(pi / 4)"));
    }

    #[test]
    fn safety_limits_and_malformed_rejection() {
        let ctx = EvalContext::default();
        for bad in ["", "   ", "1 / 0", "1 % 0", "sqrt(-1)", "10^400", "1 2", "1 +", "(1 + 2", "1 + 2)", "unknown(1)", "clamp(5, 10, 0)", "1e"] {
            assert_eq!(eval_expr(bad, ctx), None, "expected None for {bad:?}");
        }
        assert_eq!(eval_expr(&format!("{}1{}", "(".repeat(40), ")".repeat(40)), ctx), None);
        let many = std::iter::repeat_n("1", 130).collect::<Vec<_>>().join("+");
        assert_eq!(eval_expr(&many, ctx), None);
        assert!(is_valid_expr("sin(0.5) * 2"));
        assert!(!is_valid_expr("1 / 0"));
        assert!(!is_valid_expr("x / 0"));
        assert!(!is_valid_expr("unknown(x)"));
    }

    #[test]
    fn valid_expr_accepts_variable_expressions_that_divide_at_probe_values() {
        assert!(is_valid_expr("1 / (x - 1)"));
        assert!(is_valid_expr("1 / i"));
        assert!(is_valid_expr("sqrt(x - 10)"));
        approx(eval_expr("1 / (x - 1)", EvalContext { current: 5.0, ..Default::default() }), 0.25, 1e-5);
        assert_eq!(eval_expr("1 / (x - 1)", EvalContext { current: 1.0, ..Default::default() }), None);
    }
}
