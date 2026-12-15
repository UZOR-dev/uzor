//! Shared keypad state for standalone and embedded calculators.
use crate::formula::{self, Error};
#[cfg(feature = "figures")]
pub mod keypad;
use rust_decimal::Decimal;

const MAX_LEN: usize = 128;
const OPERATORS: [char; 4] = ['+', '-', '*', '/'];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Digit(u8),
    Decimal,
    Add,
    Subtract,
    Multiply,
    Divide,
    Clear,
    Backspace,
    Equal,
}

#[derive(Clone, Debug, Default)]
pub struct Calculator {
    expression: String,
    previous: Option<String>,
    replace_on_entry: bool,
}

impl Calculator {
    /// An operator continues from the seed. Numeric input replaces it.
    pub fn seed(value: i32) -> Self {
        Self {
            expression: value.to_string(),
            previous: None,
            replace_on_entry: true,
        }
    }

    pub fn expression(&self) -> &str {
        &self.expression
    }

    /// The arithmetic just evaluated, retained until the next accepted key.
    pub fn previous(&self) -> Option<&str> {
        self.previous.as_deref()
    }

    pub fn empty(&self) -> bool {
        self.expression.is_empty()
    }

    pub fn result(&self) -> Result<Decimal, Error> {
        if self.empty() {
            return Err(Error::Empty);
        }
        formula::evaluate(&self.expression, |_, _| None).map(|n| n.value)
    }

    pub fn key(c: char) -> Option<Key> {
        Some(match c {
            '0'..='9' => Key::Digit(c as u8 - b'0'),
            '.' | ',' => Key::Decimal,
            '+' => Key::Add,
            '-' | '−' => Key::Subtract,
            '*' | '×' => Key::Multiply,
            '/' | '÷' => Key::Divide,
            'c' | 'C' | '\x1b' => Key::Clear,
            '\x08' | '\x7f' | '⌫' => Key::Backspace,
            '=' | '\r' | '\n' => Key::Equal,
            _ => return None,
        })
    }

    /// Return false without changing the expression if a key or calculation fails.
    pub fn press(&mut self, key: Key) -> bool {
        let accepted = match key {
            Key::Digit(n) if n < 10 => self.number(char::from(b'0' + n)),
            Key::Digit(_) => false,
            Key::Decimal => self.number('.'),
            Key::Add => self.operator('+'),
            Key::Subtract => self.operator('-'),
            Key::Multiply => self.operator('*'),
            Key::Divide => self.operator('/'),
            Key::Clear => {
                self.expression.clear();
                true
            }
            Key::Backspace => self.expression.pop().is_some(),
            Key::Equal => {
                let Ok(value) = self.result() else {
                    return false;
                };
                let result = value.normalize().to_string();
                if self.expression != result {
                    self.previous = Some(std::mem::replace(&mut self.expression, result));
                }
                true
            }
        };
        if accepted {
            if key != Key::Equal { self.previous = None; }
            self.replace_on_entry = key == Key::Equal;
        }
        accepted
    }

    fn number(&mut self, c: char) -> bool {
        let text = &mut self.expression;
        if self.replace_on_entry {
            text.clear();
        }
        let before = text.len();
        let start = text.rfind(OPERATORS).map_or(0, |i| i + 1);
        if c == '.' && start == before {
            text.push('0');
        }
        text.push(c);
        // The formula parser can round over-precise literals. Reject them at entry.
        if text.len() > MAX_LEN || Decimal::from_str_exact(&text[start..]).is_err() {
            text.truncate(before);
            return false;
        }
        true
    }

    fn operator(&mut self, op: char) -> bool {
        let text = &mut self.expression;
        let pending_sign = text.as_str() == "-" || text.ends_with("*-") || text.ends_with("/-");
        if pending_sign || (text.is_empty() && op != '-') {
            return false;
        }
        if text.ends_with(OPERATORS) && !(op == '-' && text.ends_with(['*', '/'])) {
            text.pop();
        }
        if text.len() >= MAX_LEN {
            return false;
        }
        text.push(op);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enter(calc: &mut Calculator, text: &str) {
        for c in text.chars() {
            let key = Calculator::key(c).unwrap();
            assert!(calc.press(key), "rejected {c:?} in {text}");
        }
    }

    #[test]
    fn decimal_preview_is_exact_and_respects_precedence() {
        let mut calc = Calculator::default();
        enter(&mut calc, ",1+0.2×2");
        assert_eq!(calc.expression(), "0.1+0.2*2");
        assert_eq!(calc.result(), Ok(Decimal::new(5, 1)));
        enter(&mut calc, ".");
        assert!(!calc.press(Key::Decimal));
        assert_eq!(calc.expression(), "0.1+0.2*2.");
    }

    #[test]
    fn seed_and_answer_accept_continuation_or_replacement() {
        let mut calc = Calculator::seed(-12);
        enter(&mut calc, "÷-3=+2=×5=");
        assert_eq!(calc.expression(), "30");
        assert_eq!(calc.previous(),Some("6*5"));
        enter(&mut calc, "7");
        assert_eq!(calc.expression(), "7");
        assert_eq!(calc.previous(), None);
        let mut fresh = Calculator::seed(42);
        assert!(!fresh.press(Key::Digit(255)));
        enter(&mut fresh, "9");
        assert_eq!(fresh.expression(), "9");
    }

    #[test]
    fn failed_equal_preserves_input_for_correction() {
        let mut calc = Calculator::default();
        enter(&mut calc, "8/0");
        assert_eq!(calc.result(), Err(Error::Divide));
        assert!(!calc.press(Key::Equal));
        enter(&mut calc, "⌫2=");
        assert_eq!(calc.expression(), "4");
        assert!(calc.press(Key::Clear));
        assert!(calc.empty());
        assert_eq!(calc.result(), Err(Error::Empty));
    }

    #[test]
    fn rejects_inexact_digits_and_reports_arithmetic_overflow() {
        let mut calc = Calculator::default();
        enter(&mut calc, &format!("0.{}1", "0".repeat(27)));
        assert!(!calc.press(Key::Digit(9)));
        assert_eq!(calc.result(), Ok(Decimal::new(1, 28)));
        calc.press(Key::Clear);
        enter(&mut calc, &Decimal::MAX.to_string());
        assert!(!calc.press(Key::Digit(1)));
        enter(&mut calc, "+1");
        assert_eq!(calc.result(), Err(Error::Limit));
    }

    #[test]
    fn bounds_long_input_without_losing_backspace() {
        let mut calc = Calculator::default();
        enter(&mut calc, &"1+".repeat(MAX_LEN / 2));
        assert!(!calc.press(Key::Digit(1)));
        assert!(!calc.press(Key::Decimal));
        assert_eq!(calc.expression().len(), MAX_LEN);
        assert!(calc.press(Key::Backspace));
        assert_eq!(calc.result(), Ok(Decimal::from(MAX_LEN as u32 / 2)));
    }
}
