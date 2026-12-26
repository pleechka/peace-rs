//! Runs functions written in AutoIt. It knows as much of the language as the functions of Peace need
//! that make the text for Equalizer APO, and stops with a message at everything else.
use std::{cell::RefCell, collections::HashMap, rc::Rc};

pub type Sections = HashMap<String, HashMap<String, String>>;

#[derive(Clone, Debug)]
pub enum Value {
    Int(i64),
    Float(f64),
    Bool(bool),
    Text(Rc<str>),
    /// Shared by everybody who has it. Peace only hands arrays over with `ByRef`.
    Array(Rc<RefCell<Array>>),
    /// What `IniRead` gets as the name of a file.
    File(Rc<Sections>),
}
use Value::*;

/// The size is fixed, and an item is an empty text until something is stored there.
#[derive(Clone, Debug, Default)]
pub struct Array { size: Vec<usize>, items: HashMap<Vec<usize>, Value> }

impl Array {
    pub fn empty(size: &[usize]) -> Value { Array(Rc::new(RefCell::new(self::Array { size: size.to_vec(), items: HashMap::new() }))) }

    pub fn of(values: Vec<Value>) -> Value {
        let mut all = self::Array { size: vec![values.len()], items: HashMap::new() };
        for (i, v) in values.into_iter().enumerate() {
            // An array of arrays is one with two dimensions.
            if let Array(row) = &v {
                let row = row.borrow();
                all.size = vec![all.size[0], row.size[0]];
                all.items.extend(row.items.iter().map(|(k, v)| (vec![i, k[0]], v.clone())));
            } else { all.items.insert(vec![i], v); }
        }
        Array(Rc::new(RefCell::new(all)))
    }

    fn check(&self, at: &[usize]) {
        assert!(at.len() == self.size.len() && at.iter().zip(&self.size).all(|(i, n)| i < n), "no item {at:?} in an array of {:?}", self.size);
    }

    pub fn get(&self, at: &[usize]) -> Value {
        self.check(at);
        self.items.get(at).cloned().unwrap_or_else(|| text(""))
    }

    fn set(&mut self, at: Vec<usize>, v: Value) {
        self.check(&at);
        self.items.insert(at, v);
    }

    fn resize(&mut self, size: Vec<usize>) {
        self.items.retain(|k, _| k.iter().zip(&size).all(|(i, n)| i < n));
        self.size = size;
    }
}

pub fn text(s: &str) -> Value { Text(s.into()) }

/// The number at the start of a text.
fn parse(s: &str) -> Value {
    let s = s.trim_start();
    let digits = |from: usize| s[from..].bytes().take_while(u8::is_ascii_digit).count();
    let start = s.starts_with(['+', '-']) as usize;
    let mut end = start + digits(start);
    let mut whole = end > start;
    if s[end..].starts_with('.') && (whole || digits(end + 1) > 0) {
        end += 1 + digits(end + 1);
        whole = false;
    } else if !whole { return Int(0); }
    if s[end..].starts_with(['e', 'E']) {
        let sign = s[end + 1..].starts_with(['+', '-']) as usize;
        let n = digits(end + 1 + sign);
        if n > 0 { (end, whole) = (end + 1 + sign + n, false); }
    }
    match s[..end].parse() {
        Ok(n) if whole => Int(n),
        _ => Float(s[..end].parse().unwrap()),
    }
}

/// Like `%.15g` in C.
fn short(v: f64) -> String {
    if v == 0.0 { return "0".into(); }
    let trim = |s: String| if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
    let scientific = format!("{v:.14e}");
    let (digits, exponent) = scientific.split_once('e').unwrap();
    let exponent: i32 = exponent.parse().unwrap();
    if (-4..15).contains(&exponent) { return trim(format!("{v:.*}", (14 - exponent) as usize)); }
    format!("{}e{}{:02}", trim(digits.into()), if exponent < 0 { '-' } else { '+' }, exponent.abs())
}

impl Value {
    fn number(&self) -> Value {
        match self { Int(_) | Float(_) => self.clone(), Bool(b) => Int(*b as i64), Text(s) => parse(s), _ => panic!("{self:?} is not a number") }
    }

    fn float(&self) -> f64 { match self.number() { Int(n) => n as f64, Float(v) => v, _ => unreachable!() } }

    fn int(&self) -> i64 { match self.number() { Int(n) => n, Float(v) => v as i64, _ => unreachable!() } }

    fn index(&self) -> usize { usize::try_from(self.int()).expect("a place in an array") }

    pub fn string(&self) -> String {
        match self { Int(n) => n.to_string(), Float(v) => short(*v), Bool(b) => if *b { "True" } else { "False" }.into(), Text(s) => s.to_string(), _ => String::new() }
    }

    fn truth(&self) -> bool { match self { Bool(b) => *b, Text(s) => !s.is_empty(), Array(_) | File(_) => true, _ => self.float() != 0.0 } }

    /// Two texts are compared as texts and without case, everything else as numbers.
    fn compare(&self, other: &Value) -> std::cmp::Ordering {
        match (self, other) {
            (Text(a), Text(b)) => a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()),
            _ => self.float().partial_cmp(&other.float()).expect("numbers"),
        }
    }

    fn equals(&self, other: &Value) -> bool { self.compare(other).is_eq() }
}

// ------------------------------------------------------------ reading the source

#[derive(Debug, Clone, PartialEq)]
enum Token { Number(String), Quoted(String), Variable(String), Macro(String), Name(String), Sign(&'static str) }

const SIGNS: [&str; 24] = ["&=", "+=", "-=", "*=", "/=", "<>", "<=", ">=", "==", "-", "+", "*", "/", "^", "&", "=", "<", ">", "?", ":", "(", ")", ",", "["];

/// The words of a line. A semicolon starts a comment.
fn words(line: &str) -> Vec<Token> {
    let (mut all, mut rest) = (Vec::new(), line.trim_start());
    while let Some(c) = rest.chars().next() {
        let length = |from: usize, good: fn(char) -> bool| from + rest[from..].find(|c| !good(c)).unwrap_or(rest.len() - from);
        let name = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let end;
        match c {
            ';' => break,
            '"' | '\'' => {
                let mut quoted = String::new();
                let mut at = 1;
                // Two quotes in a row stand for one.
                loop {
                    let n = rest[at..].find(c).unwrap_or_else(|| panic!("no end of the text in {line}"));
                    quoted += &rest[at..at + n];
                    at += n + 1;
                    if !rest[at..].starts_with(c) { break; }
                    quoted.push(c);
                    at += 1;
                }
                all.push(Token::Quoted(quoted));
                end = at;
            }
            '$' | '@' => {
                end = length(1, name);
                let word = rest[1..end].to_ascii_lowercase();
                all.push(if c == '$' { Token::Variable(word) } else { Token::Macro(word) });
            }
            '0'..='9' | '.' => {
                end = length(0, |c| c.is_ascii_digit() || c == '.');
                all.push(Token::Number(rest[..end].into()));
            }
            _ if name(c) => {
                end = length(0, name);
                all.push(Token::Name(rest[..end].to_ascii_lowercase()));
            }
            ']' => { all.push(Token::Sign("]")); end = 1; }
            _ => {
                let sign = SIGNS.into_iter().find(|s| rest.starts_with(s)).unwrap_or_else(|| panic!("what is {c} in {line}"));
                all.push(Token::Sign(sign));
                end = sign.len();
            }
        }
        rest = rest[end..].trim_start();
    }
    all
}

#[derive(Debug)]
enum Expression {
    Value(Value),
    List(Vec<Expression>),
    Variable(String, Vec<Expression>),
    Call(String, Vec<Expression>),
    Not(Box<Expression>),
    Negative(Box<Expression>),
    Two(&'static str, Box<Expression>, Box<Expression>),
    /// Condition, then, else.
    Choice(Box<[Expression; 3]>),
}

#[derive(Debug)]
enum Step {
    Run(Expression),
    /// The sign is the one in front of `=`, like in `&=`.
    Set(String, Vec<Expression>, Option<&'static str>, Expression),
    Local(String, Vec<Expression>, Option<Expression>),
    Resize(String, Vec<Expression>),
    If(Vec<(Expression, Vec<Step>)>, Vec<Step>),
    Switch(Expression, Vec<(Vec<Expression>, Vec<Step>)>),
    /// Variable, from, to, step.
    For(String, [Expression; 3], Vec<Step>),
    While(Expression, Vec<Step>),
    Until(Vec<Step>, Expression),
    Continue,
    Exit,
    Return(Expression),
}

struct Parameter { name: String, by_reference: bool, default: Option<Expression> }
struct Function { parameters: Vec<Parameter>, steps: Vec<Step> }

/// The words of one line and how far they are read.
struct Line<'a> { source: &'a str, words: Vec<Token>, at: usize }

impl<'a> Line<'a> {
    fn new(source: &'a str) -> Self { Line { source, words: words(source), at: 0 } }

    fn sees(&self, sign: &str) -> bool { matches!(self.words.get(self.at), Some(Token::Sign(s)) if *s == sign) }
    fn sees_name(&self, name: &str) -> bool { matches!(self.words.get(self.at), Some(Token::Name(n)) if n == name) }
    fn takes(&mut self, sign: &str) -> bool { let yes = self.sees(sign); self.at += yes as usize; yes }
    fn takes_name(&mut self, name: &str) -> bool { let yes = self.sees_name(name); self.at += yes as usize; yes }
    fn needs(&mut self, sign: &str) { if !self.takes(sign) { self.fail(sign) } }
    fn needs_name(&mut self, name: &str) { if !self.takes_name(name) { self.fail(name) } }
    fn done(&self) -> bool { self.at == self.words.len() }
    fn ends(&self) { if !self.done() { self.fail("the end") } }
    fn fail(&self, wanted: &str) -> ! { panic!("{wanted} expected instead of {:?} in: {}", self.words.get(self.at), self.source.trim()) }

    fn variable(&mut self) -> String {
        let Some(Token::Variable(name)) = self.words.get(self.at) else { self.fail("a variable") };
        self.at += 1;
        name.clone()
    }

    fn expression(&mut self) -> Expression {
        let condition = self.two(1);
        if !self.takes("?") { return condition; }
        let yes = self.expression();
        self.needs(":");
        Expression::Choice(Box::new([condition, yes, self.expression()]))
    }

    /// The operator that comes next and how strongly it binds.
    fn operator(&self) -> Option<(&'static str, u8)> {
        Some(match self.words.get(self.at)? {
            Token::Name(n) if n == "or" => ("or", 1),
            Token::Name(n) if n == "and" => ("and", 1),
            Token::Sign(s) => (*s, match *s { "=" | "==" | "<>" | "<" | ">" | "<=" | ">=" => 2, "&" => 3, "+" | "-" => 4, "*" | "/" => 5, "^" => 6, _ => return None }),
            _ => return None,
        })
    }

    fn two(&mut self, least: u8) -> Expression {
        let mut left = self.one();
        while let Some((sign, strength)) = self.operator().filter(|o| o.1 >= least) {
            self.at += 1;
            left = Expression::Two(sign, Box::new(left), Box::new(self.two(strength + 1)));
        }
        left
    }

    fn one(&mut self) -> Expression {
        if self.takes_name("not") { return Expression::Not(Box::new(self.one())); }
        if self.takes("-") { return Expression::Negative(Box::new(self.one())); }
        // A plus only makes a number of a text.
        if self.takes("+") { return Expression::Call("number".into(), vec![self.one()]); }
        let Some(word) = self.words.get(self.at).cloned() else { self.fail("a value") };
        self.at += 1;
        match word {
            Token::Number(n) => Expression::Value(parse(&n)),
            Token::Quoted(s) => Expression::Value(text(&s)),
            Token::Macro(m) => Expression::Value(text(match m.as_str() { "crlf" => "\r\n", "tab" => "\t", "lf" => "\n", _ => panic!("what is @{m}") })),
            Token::Variable(name) => { let at = self.places(); Expression::Variable(name, at) }
            Token::Name(n) if n == "true" || n == "false" => Expression::Value(Bool(n == "true")),
            Token::Name(n) => { self.needs("("); let all = self.several(")"); Expression::Call(n, all) }
            Token::Sign("(") => { let e = self.expression(); self.needs(")"); e }
            Token::Sign("[") => Expression::List(self.several("]")),
            Token::Sign(_) => { self.at -= 1; self.fail("a value") }
        }
    }

    fn several(&mut self, end: &str) -> Vec<Expression> {
        let mut all = Vec::new();
        while !self.takes(end) {
            all.push(self.expression());
            if !self.sees(end) { self.needs(","); }
        }
        all
    }

    /// `[1][2]`
    fn places(&mut self) -> Vec<Expression> {
        let mut all = Vec::new();
        while self.takes("[") { all.append(&mut self.several("]")); }
        all
    }
}

fn function(lines: &[&str]) -> (String, Function) {
    let mut l = Line::new(lines[0]);
    l.needs_name("func");
    let Some(Token::Name(name)) = l.words.get(l.at).cloned() else { l.fail("a name") };
    l.at += 1;
    l.needs("(");
    let mut parameters = Vec::new();
    while !l.takes(")") {
        let by_reference = l.takes_name("byref");
        let name = l.variable();
        parameters.push(Parameter { name, by_reference, default: l.takes("=").then(|| l.expression()) });
        if !l.sees(")") { l.needs(","); }
    }
    let mut lines = lines[1..].iter().map(|l| Line::new(l)).filter(|l| !l.done()).collect::<Vec<_>>().into_iter();
    let (steps, end) = block(&mut lines);
    assert!(end.is_none(), "{} is not closed", name);
    (name, Function { parameters, steps })
}

type Lines<'a> = std::vec::IntoIter<Line<'a>>;

/// The steps up to a line that ends or divides a block, and that line.
fn block<'a>(lines: &mut Lines<'a>) -> (Vec<Step>, Option<Line<'a>>) {
    let mut steps = Vec::new();
    while let Some(mut l) = lines.next() {
        if ["else", "elseif", "endif", "case", "endswitch", "next", "wend", "until"].iter().any(|n| l.sees_name(n)) { return (steps, Some(l)); }
        let close = |lines: &mut Lines<'a>, name: &str| {
            let (steps, end) = block(lines);
            let mut end = end.unwrap_or_else(|| panic!("no {name}"));
            end.needs_name(name);
            (steps, end)
        };
        steps.push(if l.takes_name("if") {
            let mut condition = l.expression();
            l.needs_name("then");
            if !l.done() { Step::If(vec![(condition, simple(&mut l))], Vec::new()) } else {
                let (mut branches, mut other) = (Vec::new(), Vec::new());
                loop {
                    let (inner, end) = block(lines);
                    let mut end = end.expect("no EndIf");
                    branches.push((condition, inner));
                    if end.takes_name("elseif") {
                        condition = end.expression();
                        end.needs_name("then");
                        end.ends();
                        continue;
                    }
                    if end.takes_name("else") { (other, end) = close(lines, "endif"); } else { end.needs_name("endif"); }
                    end.ends();
                    break Step::If(branches, other);
                }
            }
        } else if l.takes_name("switch") {
            let value = l.expression();
            l.ends();
            let mut cases = Vec::new();
            let (before, mut end) = block(lines);
            assert!(before.is_empty(), "steps in front of the first Case");
            while let Some(mut case) = end.take_if(|e| e.sees_name("case")) {
                case.needs_name("case");
                let mut values = vec![case.expression()];
                while case.takes(",") { values.push(case.expression()); }
                case.ends();
                let inner;
                (inner, end) = block(lines);
                cases.push((values, inner));
            }
            end.expect("no EndSwitch").needs_name("endswitch");
            Step::Switch(value, cases)
        } else if l.takes_name("for") {
            let name = l.variable();
            l.needs("=");
            let from = l.expression();
            l.needs_name("to");
            let to = l.expression();
            let step = if l.takes_name("step") { l.expression() } else { Expression::Value(Int(1)) };
            l.ends();
            Step::For(name, [from, to, step], close(lines, "next").0)
        } else if l.takes_name("while") {
            let condition = l.expression();
            l.ends();
            Step::While(condition, close(lines, "wend").0)
        } else if l.takes_name("do") {
            let (inner, mut end) = close(lines, "until");
            Step::Until(inner, end.expression())
        } else {
            steps.append(&mut simple(&mut l));
            continue;
        });
    }
    (steps, None)
}

/// The steps of a line that isn't the start of a block. `Local` makes several.
fn simple(l: &mut Line) -> Vec<Step> {
    let mut steps = Vec::new();
    let (local, resize) = (l.takes_name("local"), l.takes_name("redim"));
    if local || resize {
        loop {
            let (name, size) = (l.variable(), l.places());
            steps.push(if local { Step::Local(name, size, l.takes("=").then(|| l.expression())) } else { Step::Resize(name, size) });
            if !l.takes(",") { break; }
        }
    } else if l.takes_name("continueloop") { steps.push(Step::Continue) } else if l.takes_name("exitloop") { steps.push(Step::Exit) } else if l.takes_name("return") {
        steps.push(Step::Return(if l.done() { Expression::Value(Int(0)) } else { l.expression() }));
    } else if matches!(l.words[l.at], Token::Variable(_)) {
        let (name, at) = (l.variable(), l.places());
        let sign = match l.words.get(l.at) {
            Some(Token::Sign("=")) => None,
            Some(Token::Sign(s @ ("&=" | "+=" | "-=" | "*=" | "/="))) => Some(&s[..1]),
            _ => l.fail("="),
        };
        l.at += 1;
        steps.push(Step::Set(name, at, sign, l.expression()));
    } else { steps.push(Step::Run(l.expression())); }
    l.ends();
    steps
}

// ------------------------------------------------------------ running it

/// What happens after a step.
enum Then { Next, Continue, Exit, Return(Value) }

#[derive(Default)]
pub struct Machine { functions: HashMap<String, Rc<Function>>, pub globals: HashMap<String, Value> }

type Locals = HashMap<String, Value>;

impl Machine {
    /// Takes some functions out of a source.
    pub fn new(source: &str, names: &[&str]) -> Machine {
        let lines: Vec<&str> = source.lines().collect();
        let mut machine = Machine::default();
        for name in names {
            let starts = |l: &&str| { let w = l.trim_start().to_ascii_lowercase(); w.strip_prefix("func ").is_some_and(|w| w.trim_start().starts_with(&format!("{}(", name.to_ascii_lowercase()))) };
            let from = lines.iter().position(starts).unwrap_or_else(|| panic!("there is no function {name}"));
            let length = lines[from..].iter().position(|l| l.trim_start().to_ascii_lowercase().starts_with("endfunc")).expect("no EndFunc");
            let (name, f) = function(&lines[from..from + length]);
            machine.functions.insert(name, Rc::new(f));
        }
        machine
    }

    pub fn set(&mut self, name: &str, v: Value) { self.globals.insert(name.to_ascii_lowercase(), v); }

    /// Sets a global variable to what the source says.
    pub fn take(&mut self, source: &str, name: &str) {
        let start = format!("Const ${name} = ");
        let line = source.lines().find(|l| l.starts_with(&start)).unwrap_or_else(|| panic!("there is no {name}"));
        let v = self.value(&Line::new(&line[start.len()..]).expression(), &mut Locals::new());
        self.set(name, v);
    }

    pub fn call(&mut self, name: &str, given: Vec<Value>) -> Value {
        let Some(f) = self.functions.get(name).cloned() else { return built_in(name, &given) };
        assert!(given.len() <= f.parameters.len(), "too much for {name}");
        let (mut locals, mut given) = (Locals::new(), given.into_iter());
        for p in &f.parameters {
            let v = match (given.next(), &p.default) { (Some(v), _) => v, (None, Some(d)) => self.value(d, &mut locals), _ => panic!("{name} needs {}", p.name) };
            assert_eq!(p.by_reference, matches!(v, Array(_)), "only arrays are handed over with ByRef: {name}, {}", p.name);
            locals.insert(p.name.clone(), v);
        }
        match self.run(&f.steps, &mut locals) { Then::Return(v) => v, _ => Int(0) }
    }

    fn variable<'a>(&'a mut self, name: &str, locals: &'a mut Locals) -> &'a mut Value {
        locals.get_mut(name).or_else(|| self.globals.get_mut(name)).unwrap_or_else(|| panic!("nobody has set ${name}"))
    }

    fn array(&mut self, name: &str, locals: &mut Locals) -> Rc<RefCell<Array>> {
        match self.variable(name, locals) { Array(a) => a.clone(), v => panic!("${name} is {v:?} and not an array") }
    }

    fn places(&mut self, at: &[Expression], locals: &mut Locals) -> Vec<usize> { at.iter().map(|e| self.value(e, locals).index()).collect() }

    fn value(&mut self, e: &Expression, locals: &mut Locals) -> Value {
        match e {
            Expression::Value(v) => v.clone(),
            Expression::List(all) => Array::of(all.iter().map(|e| self.value(e, locals)).collect()),
            Expression::Variable(name, at) if at.is_empty() => self.variable(name, locals).clone(),
            Expression::Variable(name, at) => { let at = self.places(at, locals); self.array(name, locals).borrow().get(&at) }
            Expression::Call(name, given) => { let given = given.iter().map(|e| self.value(e, locals)).collect(); self.call(name, given) }
            Expression::Not(e) => Bool(!self.value(e, locals).truth()),
            Expression::Negative(e) => match self.value(e, locals).number() { Int(n) => Int(-n), v => Float(-v.float()) },
            // The right side only counts when the left one doesn't decide.
            Expression::Two("or", a, b) => Bool(self.value(a, locals).truth() || self.value(b, locals).truth()),
            Expression::Two("and", a, b) => Bool(self.value(a, locals).truth() && self.value(b, locals).truth()),
            Expression::Two(sign, a, b) => { let a = self.value(a, locals); two(sign, &a, &self.value(b, locals)) }
            Expression::Choice(all) => { let yes = self.value(&all[0], locals).truth(); self.value(&all[if yes { 1 } else { 2 }], locals) }
        }
    }

    fn run(&mut self, steps: &[Step], locals: &mut Locals) -> Then {
        for step in steps {
            // What the inner steps say goes on to the outside, except in a loop.
            macro_rules! inner { ($steps:expr) => { match self.run($steps, locals) { Then::Next => {} other => return other } }; }
            macro_rules! round { ($steps:expr) => { match self.run($steps, locals) { Then::Next | Then::Continue => {} Then::Exit => break, back => return back } }; }
            match step {
                Step::Run(e) => { self.value(e, locals); }
                Step::Set(name, at, sign, e) => {
                    let mut v = self.value(e, locals);
                    let at = self.places(at, locals);
                    if at.is_empty() {
                        if let Some(sign) = sign { v = two(sign, self.variable(name, locals), &v); }
                        // Everything these functions don't declare belongs to the whole program.
                        if locals.contains_key(name) { locals.insert(name.clone(), v); } else { self.globals.insert(name.clone(), v); }
                    } else {
                        let array = self.array(name, locals);
                        if let Some(sign) = sign { v = two(sign, &array.borrow().get(&at), &v); }
                        array.borrow_mut().set(at, v);
                    }
                }
                Step::Local(name, size, e) => {
                    let v = match e { Some(e) => self.value(e, locals), None if size.is_empty() => text(""), None => Array::empty(&self.places(size, locals)) };
                    locals.insert(name.clone(), v);
                }
                Step::Resize(name, size) => { let size = self.places(size, locals); self.array(name, locals).borrow_mut().resize(size); }
                Step::If(branches, other) => match branches.iter().find(|b| self.value(&b.0, locals).truth()) { Some(b) => inner!(&b.1), None => inner!(other) },
                Step::Switch(e, cases) => {
                    let v = self.value(e, locals);
                    if let Some(c) = cases.iter().find(|c| c.0.iter().any(|e| self.value(e, locals).equals(&v))) { inner!(&c.1); }
                }
                Step::For(name, range, steps) => {
                    let [mut at, to, step] = [0, 1, 2].map(|i| self.value(&range[i], locals).number());
                    while if step.float() > 0.0 { at.float() <= to.float() } else { at.float() >= to.float() } {
                        locals.insert(name.clone(), at.clone());
                        round!(steps);
                        at = two("+", &at, &step);
                    }
                }
                Step::While(e, steps) => while self.value(e, locals).truth() { round!(steps); },
                Step::Until(steps, e) => loop {
                    round!(steps);
                    if self.value(e, locals).truth() { break; }
                },
                Step::Continue => return Then::Continue,
                Step::Exit => return Then::Exit,
                Step::Return(e) => return Then::Return(self.value(e, locals)),
            }
        }
        Then::Next
    }
}

fn two(sign: &str, a: &Value, b: &Value) -> Value {
    let calculate = |whole: fn(i64, i64) -> i64, broken: fn(f64, f64) -> f64| match (a.number(), b.number()) {
        (Int(a), Int(b)) => Int(whole(a, b)),
        (a, b) => Float(broken(a.float(), b.float())),
    };
    match sign {
        "&" => text(&(a.string() + &b.string())),
        "+" => calculate(|a, b| a + b, |a, b| a + b),
        "-" => calculate(|a, b| a - b, |a, b| a - b),
        "*" => calculate(|a, b| a * b, |a, b| a * b),
        "/" => Float(a.float() / b.float()),
        "^" => Float(a.float().powf(b.float())),
        "=" => Bool(a.equals(b)),
        "<>" => Bool(!a.equals(b)),
        "<" => Bool(a.compare(b).is_lt()),
        ">" => Bool(a.compare(b).is_gt()),
        "<=" => Bool(a.compare(b).is_le()),
        ">=" => Bool(a.compare(b).is_ge()),
        _ => panic!("what does {sign} do"),
    }
}

/// The functions of AutoIt. The last ones belong to Peace and ask Windows, so they get an answer here.
fn built_in(name: &str, given: &[Value]) -> Value {
    let string = |i: usize| given[i].string();
    let count = |i: usize| given[i].int().max(0) as usize;
    let second = |yes: bool| given[yes as usize].number();
    match name {
        "number" => given[0].number(),
        "string" => text(&string(0)),
        "stringlen" => Int(string(0).chars().count() as i64),
        "stringleft" => text(&string(0).chars().take(count(1)).collect::<String>()),
        "stringtrimleft" => text(&string(0).chars().skip(count(1)).collect::<String>()),
        "stringtrimright" => { let s = string(0); text(&s.chars().take(s.chars().count().saturating_sub(count(1))).collect::<String>()) }
        "stringinstr" => {
            let (s, part) = (string(0).to_ascii_lowercase(), string(1).to_ascii_lowercase());
            Int(s.find(&part).map_or(0, |i| s[..i].chars().count() as i64 + 1))
        }
        "stringreplace" => text(&string(0).replace(&string(1), &string(2))),
        "stringstripws" => {
            let (s, flags) = (string(0), given[1].int());
            if flags & 8 != 0 { return text(&s.split_whitespace().collect::<String>()); }
            let s = if flags & 1 != 0 { s.trim_start() } else { &s };
            text(if flags & 2 != 0 { s.trim_end() } else { s })
        }
        "stringformat" => {
            let format = string(0);
            let decimals = format.strip_prefix("%.").and_then(|f| f.strip_suffix('f')).and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("what is {format}"));
            text(&format!("{:.*}", decimals, given[1].float()))
        }
        "floor" => Int(given[0].float().floor() as i64),
        "mod" => two("-", &given[0], &Float(given[0].float() - given[0].float() % given[1].float())),
        "sqrt" => Float(given[0].float().sqrt()),
        "cos" => Float(given[0].float().cos()),
        "abs" => match given[0].number() { Int(n) => Int(n.abs()), v => Float(v.float().abs()) },
        "bitand" => Int(given[0].int() & given[1].int()),
        "min" => second(given[0].float() > given[1].float()),
        "max" => second(given[0].float() < given[1].float()),
        "ubound" => match &given[0] { Array(a) => Int(a.borrow().size[0] as i64), v => panic!("{v:?} is not an array") },
        "iniread" => {
            let File(file) = &given[0] else { panic!("not a file") };
            let found = file.get(&string(1).to_ascii_lowercase()).and_then(|s| s.get(&string(2).to_ascii_lowercase()));
            text(&found.cloned().unwrap_or_else(|| string(3)))
        }
        "writetolog" => Int(0),
        "fileexists" | "voicemeeterdevice" => Bool(false),
        "devicestring" => text(""),
        _ => panic!("there is no function {name}"),
    }
}
