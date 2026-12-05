//! pp-office: functions of Google Sheets that Excel does not have.
//!
//! Their names are the same in every language, so they are not in
//! `language.bin`.

use crate::{
    calc_result::CalcResult,
    expressions::{
        parser::{ArrayNode, Node},
        token::Error,
        types::CellReferenceIndex,
    },
    functions::{query, Function},
    model::Model,
};

/// Every function the engine knows, under its English name.
pub fn function_names() -> Vec<String> {
    let language = crate::language::get_default_language();
    Function::into_iter().map(|f| f.to_localized_name(language)).collect()
}

const NAMES: [(&str, Function); 8] = [
    ("SPLIT", Function::Split),
    ("JOIN", Function::Join),
    ("FLATTEN", Function::Flatten),
    ("COUNTUNIQUE", Function::Countunique),
    ("REGEXMATCH", Function::Regexmatch),
    ("ISEMAIL", Function::Isemail),
    ("ARRAYFORMULA", Function::Arrayformula),
    ("QUERY", Function::Query),
];

pub(crate) fn lookup(name: &str) -> Option<Function> {
    NAMES.iter().find(|(n, _)| *n == name).map(|(_, f)| f.clone())
}

pub(crate) fn name(function: &Function) -> String {
    NAMES.iter().find(|(_, f)| f == function).map_or_else(String::new, |(n, _)| n.to_string())
}

impl<'a> Model<'a> {
    /// `=SPLIT(text, delimiter, [split_by_each], [remove_empty_text])`
    pub(crate) fn fn_split(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.len() < 2 || args.len() > 4 {
            return CalcResult::new_args_number_error(cell);
        }
        let (text, delimiter) = match (self.get_string(&args[0], cell), self.get_string(&args[1], cell)) {
            (Ok(t), Ok(d)) => (t, d),
            (Err(e), _) | (_, Err(e)) => return e,
        };
        let mut flags = [true, true];
        for (flag, arg) in flags.iter_mut().zip(&args[2..]) {
            match self.get_boolean(arg, cell) {
                Ok(b) => *flag = b,
                Err(e) => return e,
            }
        }
        let [by_each, remove_empty] = flags;
        if delimiter.is_empty() {
            return CalcResult::new_error(Error::VALUE, cell, "SPLIT needs a delimiter".to_string());
        }
        let pieces: Vec<&str> = if by_each {
            text.split(|c| delimiter.contains(c)).collect()
        } else {
            text.split(delimiter.as_str()).collect()
        };
        let row: Vec<ArrayNode> = pieces
            .into_iter()
            .filter(|p| !(remove_empty && p.is_empty()))
            .map(|p| match p.trim().parse::<f64>() {
                Ok(n) if n.is_finite() => ArrayNode::Number(n),
                _ => ArrayNode::String(p.to_string()),
            })
            .collect();
        if row.is_empty() {
            return CalcResult::new_error(Error::VALUE, cell, "SPLIT produced no output".to_string());
        }
        CalcResult::Array(vec![row])
    }

    /// `=JOIN(delimiter, value_or_array, …)`: TEXTJOIN that keeps empty values.
    pub(crate) fn fn_join(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.len() < 2 {
            return CalcResult::new_args_number_error(cell);
        }
        let delimiter = match self.get_string(&args[0], cell) {
            Ok(d) => d,
            Err(e) => return e,
        };
        match self.values_of(&args[1..], cell) {
            Ok(values) => CalcResult::String(values.iter().map(text_of).collect::<Vec<_>>().join(&delimiter)),
            Err(e) => e,
        }
    }

    /// `=FLATTEN(range, …)`: everything, row by row, in one column.
    pub(crate) fn fn_flatten(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.is_empty() {
            return CalcResult::new_args_number_error(cell);
        }
        match self.values_of(args, cell) {
            Ok(values) => CalcResult::Array(values.into_iter().map(|v| vec![v]).collect()),
            Err(e) => e,
        }
    }

    /// `=COUNTUNIQUE(value, …)`. Text is told apart by case.
    pub(crate) fn fn_countunique(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.is_empty() {
            return CalcResult::new_args_number_error(cell);
        }
        match self.values_of(args, cell) {
            Ok(values) => {
                let unique: std::collections::HashSet<String> = values
                    .iter()
                    .filter(|v| !matches!(v, ArrayNode::Empty))
                    .map(|v| match v {
                        ArrayNode::String(s) => format!("s{s}"),
                        other => format!("v{}", text_of(other)),
                    })
                    .collect();
                CalcResult::Number(unique.len() as f64)
            }
            Err(e) => e,
        }
    }

    /// `=ISEMAIL(value)`: something@domain.tld, without spaces.
    pub(crate) fn fn_isemail(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.len() != 1 {
            return CalcResult::new_args_number_error(cell);
        }
        let text = match self.get_string(&args[0], cell) {
            Ok(t) => t,
            Err(e) => return e,
        };
        let plain = !text.chars().any(|c| c.is_whitespace() || !c.is_ascii());
        let valid = text.split_once('@').is_some_and(|(user, domain)| {
            let labels: Vec<&str> = domain.split('.').collect();
            !user.is_empty() && !domain.contains('@') && labels.len() > 1 && labels.iter().all(|l| !l.is_empty())
        });
        CalcResult::Boolean(plain && valid)
    }

    /// `=ARRAYFORMULA(expression)`: arrays spill here without being asked to,
    /// so this only has to let the value through.
    pub(crate) fn fn_arrayformula(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.len() != 1 {
            return CalcResult::new_args_number_error(cell);
        }
        match self.eval_to_array(&args[0], cell) {
            Ok(array) => CalcResult::Array(array),
            Err(e) => e,
        }
    }

    /// `=QUERY(data, query, [headers])`. See `query.rs` for the language.
    pub(crate) fn fn_query(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.len() < 2 || args.len() > 3 {
            return CalcResult::new_args_number_error(cell);
        }
        let result = self.evaluate_node_in_context(&args[0], cell);
        // Columns of a range go by their letters, those of an array by Col1…
        let first_column = match &result {
            CalcResult::Range { left, .. } => Some(left.column),
            _ => None,
        };
        let data = match self.result_to_array(result, cell) {
            Ok(d) => d,
            Err(e) => return e,
        };
        let text = match self.get_string(&args[1], cell) {
            Ok(t) => t,
            Err(e) => return e,
        };
        let headers = match args.get(2) {
            Some(arg) => match self.get_number(arg, cell) {
                Ok(n) if n >= 0.0 => Some(n as usize),
                Ok(_) => None,
                Err(e) => return e,
            },
            None => None,
        };
        match query::run(&data, &text, headers, first_column) {
            Ok(rows) => CalcResult::Array(rows),
            Err(message) => CalcResult::new_error(Error::VALUE, cell, message),
        }
    }

    /// Every value of the arguments, in reading order.
    fn values_of(&mut self, args: &[Node], cell: CellReferenceIndex) -> Result<Vec<ArrayNode>, CalcResult> {
        let mut values = Vec::new();
        for arg in args {
            values.extend(self.eval_to_array(arg, cell)?.into_iter().flatten());
        }
        Ok(values)
    }
}

fn text_of(value: &ArrayNode) -> String {
    match value {
        ArrayNode::Number(n) => n.to_string(),
        ArrayNode::String(s) => s.clone(),
        ArrayNode::Boolean(b) => b.to_string().to_uppercase(),
        ArrayNode::Error(e) => e.to_string(),
        ArrayNode::Empty => String::new(),
    }
}
