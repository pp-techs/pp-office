//! pp-office: the query language of Google Sheets' QUERY, in part:
//!
//! `select` (columns, `*`, count/sum/avg/min/max), `where` (comparisons,
//! `contains`, `starts with`, `ends with`, `like`, `matches`, `is [not] null`,
//! `date 'yyyy-mm-dd'`, and/or/not),
//! `group by`, `order by`, `limit`, `offset`, `label`, and `+ - * /`.
//!
//! Anything else is an error rather than a wrong answer.

use std::cmp::Ordering;

#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
use regex::Regex;
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
use regex_lite::Regex;

use crate::{
    expressions::{parser::ArrayNode, utils::number_to_column},
    formatter::dates::date_to_serial_number,
};

type Rows = Vec<Vec<ArrayNode>>;
type Parsed<T> = Result<T, String>;

#[derive(Clone, PartialEq)]
enum Token {
    Word(String),
    Text(String),
    Number(f64),
    Symbol(&'static str),
}

#[derive(Clone, Copy, PartialEq)]
enum Aggregate {
    Count,
    Sum,
    Avg,
    Min,
    Max,
}

/// What a column of the answer is worked out from.
#[derive(Clone, PartialEq)]
enum Expr {
    Column(usize),
    Aggregate(Aggregate, usize),
    Value(ArrayNode),
    Binary(Box<Expr>, &'static str, Box<Expr>),
}

impl Expr {
    fn sums_up(&self) -> bool {
        match self {
            Expr::Aggregate(..) => true,
            Expr::Binary(a, _, b) => a.sums_up() || b.sums_up(),
            _ => false,
        }
    }

    /// Whether every column read outside an aggregate is one of `group`.
    fn grouped_by(&self, group: &[usize]) -> bool {
        match self {
            Expr::Column(c) => group.contains(c),
            Expr::Binary(a, _, b) => a.grouped_by(group) && b.grouped_by(group),
            _ => true,
        }
    }

    /// The value for one row; `group` is what an aggregate sums up.
    fn value(&self, row: &[ArrayNode], group: &[&Vec<ArrayNode>]) -> ArrayNode {
        match self {
            Expr::Column(c) => row.get(*c).cloned().unwrap_or(ArrayNode::Empty),
            Expr::Aggregate(aggregate, c) => summed(*aggregate, *c, group),
            Expr::Value(v) => v.clone(),
            Expr::Binary(a, op, b) => match (a.value(row, group), b.value(row, group)) {
                (ArrayNode::Number(a), ArrayNode::Number(b)) => {
                    let n = match *op {
                        "+" => a + b,
                        "-" => a - b,
                        "*" => a * b,
                        _ => a / b,
                    };
                    if n.is_finite() {
                        ArrayNode::Number(n)
                    } else {
                        ArrayNode::Empty
                    }
                }
                _ => ArrayNode::Empty,
            },
        }
    }

    /// The heading of its column.
    fn title(&self, head: &[Vec<ArrayNode>]) -> String {
        let name = |c: usize| head.iter().map(|row| shown(&row[c])).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
        match self {
            Expr::Column(c) => name(*c),
            Expr::Aggregate(a, c) => format!("{} {}", aggregate_name(*a), name(*c)),
            Expr::Value(v) => shown(v),
            Expr::Binary(a, op, b) => format!("{} {op} {}", a.title(head), b.title(head)),
        }
    }
}

enum Condition {
    And(Box<Condition>, Box<Condition>),
    Or(Box<Condition>, Box<Condition>),
    Not(Box<Condition>),
    IsNull(Expr, bool),
    Matches(Expr, Regex),
    Compare(Expr, &'static str, Expr),
}

#[derive(Default)]
struct Query {
    select: Vec<Expr>,
    filter: Option<Condition>,
    group: Vec<usize>,
    order: Vec<(Expr, bool)>,
    limit: Option<usize>,
    offset: usize,
    labels: Vec<(Expr, String)>,
}

pub(crate) fn run(data: &Rows, text: &str, headers: Option<usize>, first_column: Option<i32>) -> Parsed<Rows> {
    let width = data.first().map_or(0, Vec::len);
    let names: Vec<String> = (0..width)
        .map(|i| match first_column {
            Some(first) => number_to_column(first + i as i32).unwrap_or_default(),
            None => format!("Col{}", i + 1),
        })
        .collect();
    let query = Parser { tokens: tokenize(text)?, at: 0, names }.query()?;
    let headers = headers.unwrap_or_else(|| guess_headers(data)).min(data.len());
    let (head, body) = data.split_at(headers);

    let mut rows: Vec<&Vec<ArrayNode>> = body.iter().filter(|r| query.filter.as_ref().is_none_or(|c| holds(c, r))).collect();

    let select: Vec<Expr> = if query.select.is_empty() { (0..width).map(Expr::Column).collect() } else { query.select.clone() };
    // Each line of the answer: what it shows and what it is ordered by.
    let wanted: Vec<&Expr> = select.iter().chain(query.order.iter().map(|(e, _)| e)).collect();
    let grouped = !query.group.is_empty() || wanted.iter().any(|e| e.sums_up());

    let mut lines: Vec<Vec<ArrayNode>> = if grouped {
        if wanted.iter().any(|e| !e.grouped_by(&query.group)) {
            return Err("A column that is not summed up has to be in group by".to_string());
        }
        let by_group = |a: &&Vec<ArrayNode>, b: &&Vec<ArrayNode>| {
            query.group.iter().map(|&c| compare(&a[c], &b[c])).find(|o| o.is_ne()).unwrap_or(Ordering::Equal)
        };
        rows.sort_by(by_group);
        let groups: Vec<&[&Vec<ArrayNode>]> = if query.group.is_empty() {
            vec![&rows[..]]
        } else {
            rows.chunk_by(|a, b| by_group(a, b).is_eq()).collect()
        };
        groups
            .iter()
            .map(|group| {
                let row = group.first().map_or(&[][..], |r| &r[..]);
                wanted.iter().map(|e| e.value(row, group)).collect()
            })
            .collect()
    } else {
        rows.iter().map(|row| wanted.iter().map(|e| e.value(row, &[])).collect()).collect()
    };

    lines.sort_by(|a, b| {
        query
            .order
            .iter()
            .enumerate()
            .map(|(i, (_, descending))| {
                let order = compare(&a[select.len() + i], &b[select.len() + i]);
                if *descending {
                    order.reverse()
                } else {
                    order
                }
            })
            .find(|o| o.is_ne())
            .unwrap_or(Ordering::Equal)
    });

    let titles: Vec<ArrayNode> = select
        .iter()
        .map(|item| {
            if let Some((_, label)) = query.labels.iter().find(|(i, _)| i == item) {
                return ArrayNode::String(label.clone());
            }
            ArrayNode::String(item.title(head))
        })
        .collect();

    let mut answer: Rows = Vec::new();
    if titles.iter().any(|t| !shown(t).is_empty()) {
        answer.push(titles);
    }
    answer.extend(lines.into_iter().skip(query.offset).take(query.limit.unwrap_or(usize::MAX)).map(|mut line| {
        line.truncate(select.len());
        line
    }));
    if answer.is_empty() {
        answer.push(vec![ArrayNode::String(String::new()); select.len()]);
    }
    // A spilled nothing would read as 0.
    for value in answer.iter_mut().flatten() {
        if matches!(value, ArrayNode::Empty) {
            *value = ArrayNode::String(String::new());
        }
    }
    Ok(answer)
}

/// A pattern that has to cover the whole of a value.
fn whole(pattern: &str) -> Parsed<Regex> {
    Regex::new(&format!("^(?:{pattern})$")).map_err(|_| "Invalid regular expression".to_string())
}

fn date_serial(text: &str) -> Option<f64> {
    let mut parts = text.split('-').map(|p| p.parse::<u32>().ok());
    let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
    match parts.next() {
        Some(_) => None,
        None => date_to_serial_number(day, month, i32::try_from(year).ok()?).ok().map(f64::from),
    }
}

/// A first row of words over a column of numbers is a header.
fn guess_headers(data: &Rows) -> usize {
    let Some((first, rest)) = data.split_first() else { return 0 };
    let words = first.iter().all(|v| matches!(v, ArrayNode::String(_)));
    let numbers = rest.iter().flatten().any(|v| matches!(v, ArrayNode::Number(_)));
    usize::from(words && numbers)
}

fn is_null(value: &ArrayNode) -> bool {
    match value {
        ArrayNode::Empty => true,
        ArrayNode::String(s) => s.is_empty(),
        _ => false,
    }
}

fn shown(value: &ArrayNode) -> String {
    match value {
        ArrayNode::Number(n) => n.to_string(),
        ArrayNode::String(s) => s.clone(),
        ArrayNode::Boolean(b) => b.to_string().to_uppercase(),
        ArrayNode::Error(e) => e.to_string(),
        ArrayNode::Empty => String::new(),
    }
}

/// Nothing comes first, then numbers, text and truth values.
fn compare(a: &ArrayNode, b: &ArrayNode) -> Ordering {
    let rank = |v: &ArrayNode| match v {
        v if is_null(v) => 0,
        ArrayNode::Number(_) => 1,
        ArrayNode::String(_) => 2,
        ArrayNode::Boolean(_) => 3,
        _ => 4,
    };
    match (a, b) {
        (ArrayNode::Number(a), ArrayNode::Number(b)) => a.total_cmp(b),
        (ArrayNode::Boolean(a), ArrayNode::Boolean(b)) => a.cmp(b),
        (ArrayNode::String(a), ArrayNode::String(b)) => a.cmp(b),
        _ => rank(a).cmp(&rank(b)),
    }
}

fn aggregate_name(aggregate: Aggregate) -> &'static str {
    match aggregate {
        Aggregate::Count => "count",
        Aggregate::Sum => "sum",
        Aggregate::Avg => "avg",
        Aggregate::Min => "min",
        Aggregate::Max => "max",
    }
}

fn summed(aggregate: Aggregate, column: usize, group: &[&Vec<ArrayNode>]) -> ArrayNode {
    let values = group.iter().map(|row| &row[column]).filter(|v| !is_null(v));
    let numbers = || {
        values.clone().filter_map(|v| match v {
            ArrayNode::Number(n) => Some(*n),
            _ => None,
        })
    };
    let number = |n: Option<f64>| n.map_or(ArrayNode::Empty, ArrayNode::Number);
    match aggregate {
        Aggregate::Count => ArrayNode::Number(values.count() as f64),
        Aggregate::Sum => number(numbers().reduce(|a, b| a + b)),
        Aggregate::Avg => {
            let count = numbers().count();
            number((count > 0).then(|| numbers().sum::<f64>() / count as f64))
        }
        Aggregate::Min => number(numbers().reduce(f64::min)),
        Aggregate::Max => number(numbers().reduce(f64::max)),
    }
}

fn holds(condition: &Condition, row: &[ArrayNode]) -> bool {
    let value = |e: &Expr| e.value(row, &[]);
    match condition {
        Condition::And(a, b) => holds(a, row) && holds(b, row),
        Condition::Or(a, b) => holds(a, row) || holds(b, row),
        Condition::Not(a) => !holds(a, row),
        Condition::IsNull(o, wanted) => is_null(&value(o)) == *wanted,
        Condition::Matches(o, pattern) => !is_null(&value(o)) && pattern.is_match(&shown(&value(o))),
        Condition::Compare(a, op, b) => {
            let (a, b) = (value(a), value(b));
            // Nothing is neither equal to, more nor less than anything.
            if is_null(&a) || is_null(&b) {
                return false;
            }
            match *op {
                "contains" => shown(&a).contains(&shown(&b)),
                "starts" => shown(&a).starts_with(&shown(&b)),
                "ends" => shown(&a).ends_with(&shown(&b)),
                "=" => compare(&a, &b).is_eq(),
                "!=" => compare(&a, &b).is_ne(),
                "<" => compare(&a, &b).is_lt(),
                ">" => compare(&a, &b).is_gt(),
                "<=" => compare(&a, &b).is_le(),
                _ => compare(&a, &b).is_ge(),
            }
        }
    }
}

fn tokenize(text: &str) -> Parsed<Vec<Token>> {
    let mut tokens = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_whitespace() {
            continue;
        }
        if c == '\'' || c == '"' {
            let mut s = String::new();
            loop {
                match chars.next() {
                    Some(q) if q == c => break,
                    Some(other) => s.push(other),
                    None => return Err("A quote is not closed".to_string()),
                }
            }
            tokens.push(Token::Text(s));
        } else if c.is_alphanumeric() || c == '_' {
            let mut s = c.to_string();
            while let Some(&n) = chars.peek() {
                if !(n.is_alphanumeric() || n == '_' || n == '.') {
                    break;
                }
                s.push(n);
                chars.next();
            }
            tokens.push(match s.parse::<f64>() {
                Ok(n) if n.is_finite() => Token::Number(n),
                _ => Token::Word(s),
            });
        } else {
            let two = chars.peek().map(|&n| format!("{c}{n}"));
            let symbol = match two.as_deref() {
                Some("!=" | "<>") => "!=",
                Some("<=") => "<=",
                Some(">=") => ">=",
                _ => {
                    tokens.push(Token::Symbol(match c {
                        '=' => "=",
                        '<' => "<",
                        '>' => ">",
                        '(' => "(",
                        ')' => ")",
                        ',' => ",",
                        '*' => "*",
                        '+' => "+",
                        '-' => "-",
                        '/' => "/",
                        other => return Err(format!("QUERY does not know “{other}”")),
                    }));
                    continue;
                }
            };
            chars.next();
            tokens.push(Token::Symbol(symbol));
        }
    }
    Ok(tokens)
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
    names: Vec<String>,
}

impl Parser {
    fn query(mut self) -> Parsed<Query> {
        let mut query = Query::default();
        if self.word("select") && !self.symbol("*") {
            query.select = self.list(Self::sum)?;
        }
        if self.word("where") {
            query.filter = Some(self.or()?);
        }
        if self.word("group") {
            self.expect_word("by")?;
            query.group = self.list(Self::column)?;
        }
        if self.word("order") {
            self.expect_word("by")?;
            query.order = self.list(|p| {
                let item = p.sum()?;
                let descending = p.word("desc");
                if !descending {
                    p.word("asc");
                }
                Ok((item, descending))
            })?;
        }
        if self.word("limit") {
            query.limit = Some(self.count()?);
        }
        if self.word("offset") {
            query.offset = self.count()?;
        }
        if self.word("label") {
            query.labels = self.list(|p| {
                let item = p.sum()?;
                match p.next() {
                    Some(Token::Text(label)) => Ok((item, label)),
                    _ => Err("label needs a name in quotes".to_string()),
                }
            })?;
        }
        if self.at < self.tokens.len() {
            return Err("QUERY does not understand the whole of this query".to_string());
        }
        Ok(query)
    }

    fn next(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.at).cloned();
        self.at += 1;
        token
    }

    /// Takes the keyword if it comes next.
    fn word(&mut self, word: &str) -> bool {
        let found = matches!(self.tokens.get(self.at), Some(Token::Word(w)) if w.eq_ignore_ascii_case(word));
        self.at += usize::from(found);
        found
    }

    fn expect_word(&mut self, word: &str) -> Parsed<()> {
        if self.word(word) {
            Ok(())
        } else {
            Err(format!("Expected “{word}”"))
        }
    }

    fn symbol(&mut self, symbol: &str) -> bool {
        let found = matches!(self.tokens.get(self.at), Some(Token::Symbol(s)) if *s == symbol);
        self.at += usize::from(found);
        found
    }

    fn list<T>(&mut self, mut one: impl FnMut(&mut Self) -> Parsed<T>) -> Parsed<Vec<T>> {
        let mut items = vec![one(self)?];
        while self.symbol(",") {
            items.push(one(self)?);
        }
        Ok(items)
    }

    fn count(&mut self) -> Parsed<usize> {
        match self.next() {
            Some(Token::Number(n)) if n >= 0.0 => Ok(n as usize),
            _ => Err("Expected a number".to_string()),
        }
    }

    fn quoted(&mut self) -> Parsed<String> {
        match self.next() {
            Some(Token::Text(s)) => Ok(s),
            _ => Err("Expected text in quotes".to_string()),
        }
    }

    fn named(&self, name: &str) -> Parsed<usize> {
        self.names.iter().position(|n| n == name).ok_or_else(|| format!("There is no column “{name}”"))
    }

    fn column(&mut self) -> Parsed<usize> {
        match self.next() {
            Some(Token::Word(name)) => self.named(&name),
            _ => Err("Expected a column".to_string()),
        }
    }

    /// Terms added and taken away.
    fn sum(&mut self) -> Parsed<Expr> {
        let mut left = self.product()?;
        loop {
            let op = if self.symbol("+") {
                "+"
            } else if self.symbol("-") {
                "-"
            } else {
                return Ok(left);
            };
            left = Expr::Binary(Box::new(left), op, Box::new(self.product()?));
        }
    }

    fn product(&mut self) -> Parsed<Expr> {
        let mut left = self.term()?;
        loop {
            let op = if self.symbol("*") {
                "*"
            } else if self.symbol("/") {
                "/"
            } else {
                return Ok(left);
            };
            left = Expr::Binary(Box::new(left), op, Box::new(self.term()?));
        }
    }

    fn term(&mut self) -> Parsed<Expr> {
        if self.symbol("(") {
            let inner = self.sum()?;
            return if self.symbol(")") { Ok(inner) } else { Err("Expected “)”".to_string()) };
        }
        if self.symbol("-") {
            return Ok(Expr::Binary(Box::new(Expr::Value(ArrayNode::Number(0.0))), "-", Box::new(self.term()?)));
        }
        let aggregates = [Aggregate::Count, Aggregate::Sum, Aggregate::Avg, Aggregate::Min, Aggregate::Max];
        for aggregate in aggregates {
            let before = self.at;
            if self.word(aggregate_name(aggregate)) {
                if self.symbol("(") {
                    let column = self.column()?;
                    if !self.symbol(")") {
                        return Err("Expected “)”".to_string());
                    }
                    return Ok(Expr::Aggregate(aggregate, column));
                }
                self.at = before;
            }
        }
        match self.next() {
            Some(Token::Number(n)) => Ok(Expr::Value(ArrayNode::Number(n))),
            Some(Token::Text(s)) => Ok(Expr::Value(ArrayNode::String(s))),
            Some(Token::Word(w)) if w.eq_ignore_ascii_case("true") => Ok(Expr::Value(ArrayNode::Boolean(true))),
            Some(Token::Word(w)) if w.eq_ignore_ascii_case("false") => Ok(Expr::Value(ArrayNode::Boolean(false))),
            Some(Token::Word(w)) if w.eq_ignore_ascii_case("date") && matches!(self.tokens.get(self.at), Some(Token::Text(_))) => {
                let text = self.quoted()?;
                let serial = date_serial(&text).ok_or_else(|| format!("“{text}” is not a yyyy-mm-dd date"))?;
                Ok(Expr::Value(ArrayNode::Number(serial)))
            }
            Some(Token::Word(name)) => Ok(Expr::Column(self.named(&name)?)),
            _ => Err("Expected a column or a value".to_string()),
        }
    }

    /// A value of one row, as `where` compares them.
    fn operand(&mut self) -> Parsed<Expr> {
        let e = self.sum()?;
        if e.sums_up() {
            return Err("where cannot sum up".to_string());
        }
        Ok(e)
    }

    fn or(&mut self) -> Parsed<Condition> {
        let mut left = self.and()?;
        while self.word("or") {
            left = Condition::Or(Box::new(left), Box::new(self.and()?));
        }
        Ok(left)
    }

    fn and(&mut self) -> Parsed<Condition> {
        let mut left = self.not()?;
        while self.word("and") {
            left = Condition::And(Box::new(left), Box::new(self.not()?));
        }
        Ok(left)
    }

    fn not(&mut self) -> Parsed<Condition> {
        if self.word("not") {
            return Ok(Condition::Not(Box::new(self.not()?)));
        }
        // A bracket holds a condition, or the start of a value: `(C + 1) > 2`.
        let before = self.at;
        if self.symbol("(") {
            if let Ok(inner) = self.or() {
                if self.symbol(")") {
                    return Ok(inner);
                }
            }
            self.at = before;
        }
        let left = self.operand()?;
        if self.word("is") {
            let negated = self.word("not");
            self.expect_word("null")?;
            return Ok(Condition::IsNull(left, !negated));
        }
        if self.word("matches") {
            let pattern = self.quoted()?;
            return Ok(Condition::Matches(left, whole(&pattern)?));
        }
        if self.word("like") {
            // `%` is any run of characters and `_` one of them.
            let pattern: String = self
                .quoted()?
                .chars()
                .map(|c| match c {
                    '%' => "(?s:.*)".to_string(),
                    '_' => "(?s:.)".to_string(),
                    c if c.is_ascii_punctuation() => format!("\\{c}"),
                    c => c.to_string(),
                })
                .collect();
            return Ok(Condition::Matches(left, whole(&pattern)?));
        }
        let op = if self.word("contains") {
            "contains"
        } else if self.word("starts") {
            self.expect_word("with")?;
            "starts"
        } else if self.word("ends") {
            self.expect_word("with")?;
            "ends"
        } else {
            match self.next() {
                Some(Token::Symbol(s @ ("=" | "!=" | "<" | ">" | "<=" | ">="))) => s,
                _ => return Err("Expected a comparison".to_string()),
            }
        };
        Ok(Condition::Compare(left, op, self.operand()?))
    }
}
