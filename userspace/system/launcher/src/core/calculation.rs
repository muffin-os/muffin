use std::fmt;
use std::iter::Peekable;
use std::str::Chars;

// `read_number` multiplies a term by 10, and `Display` multiplies a remainder, which is smaller
// than the denominator, by 10. The products must fit into `i128`.
const MAX_TERM: i128 = 10_i128.pow(30);

const MAX_SIGNIFICANT_FRACTION_DIGITS: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CalculationError {
    Incomplete,
    NotACalculation,
    DivisionByZero,
    TooManyDigits,
}

impl CalculationError {
    pub const fn reason(self) -> &'static str {
        match self {
            Self::Incomplete => "The calculation is not complete.",
            Self::NotACalculation => "This is not a calculation.",
            Self::DivisionByZero => "A division by 0 has no result.",
            Self::TooManyDigits => "The numbers have too many digits.",
        }
    }
}

// We calculate with fractions, because `100.1 - 100` with `f64` gives
// 0.09999999999999432.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Number {
    numerator: i128,
    denominator: i128,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Calculation {
    pub value: Number,
    pub has_binary_operator: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BinaryOperator {
    Add,
    Subtract,
    Multiply,
    Divide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PendingOperation {
    Negate,
    Binary {
        left: Number,
        operator: BinaryOperator,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pending {
    Operation(PendingOperation),
    Parenthesis,
}

// The user can type any number of parentheses, so we keep the pending operations in a list.
// A recursive parser can overflow the call stack.
pub fn calculate(text: &str) -> Result<Calculation, CalculationError> {
    let mut pending = Vec::new();
    let mut operand: Option<Number> = None;
    let mut has_binary_operator = false;
    let mut chars = text.chars().peekable();
    while let Some(&next) = chars.peek() {
        if next.is_ascii_digit() || next == '.' {
            if operand.is_some() {
                return Err(CalculationError::NotACalculation);
            }
            operand = Some(read_number(&mut chars)?);
            continue;
        }
        chars.next();
        match (next, operand) {
            (space, _) if space.is_whitespace() => {}
            ('(', None) => pending.push(Pending::Parenthesis),
            (')', Some(mut value)) => {
                loop {
                    match pending.pop() {
                        Some(Pending::Operation(operation)) => value = operation.apply(value)?,
                        Some(Pending::Parenthesis) => break,
                        None => return Err(CalculationError::NotACalculation),
                    }
                }
                operand = Some(value);
            }
            ('-' | '−', None) => pending.push(Pending::Operation(PendingOperation::Negate)),
            ('+', None) => {}
            (sign, Some(mut left)) => {
                let operator =
                    BinaryOperator::from_sign(sign).ok_or(CalculationError::NotACalculation)?;
                while let Some(&Pending::Operation(earlier)) = pending.last()
                    && earlier.precedence() >= operator.precedence()
                {
                    pending.pop();
                    left = earlier.apply(left)?;
                }
                pending.push(Pending::Operation(PendingOperation::Binary {
                    left,
                    operator,
                }));
                operand = None;
                has_binary_operator = true;
            }
            _ => return Err(CalculationError::NotACalculation),
        }
    }
    let mut value = operand.ok_or(CalculationError::Incomplete)?;
    while let Some(entry) = pending.pop() {
        match entry {
            Pending::Operation(operation) => value = operation.apply(value)?,
            Pending::Parenthesis => return Err(CalculationError::Incomplete),
        }
    }
    Ok(Calculation {
        value,
        has_binary_operator,
    })
}

fn read_number(chars: &mut Peekable<Chars>) -> Result<Number, CalculationError> {
    let mut numerator: i128 = 0;
    let mut denominator: i128 = 1;
    let mut has_digit = false;
    let mut has_point = false;
    while let Some(&next) = chars.peek() {
        if let Some(digit) = next.to_digit(10) {
            numerator = numerator * 10 + i128::from(digit);
            if has_point {
                denominator *= 10;
            }
            if numerator > MAX_TERM || denominator > MAX_TERM {
                return Err(CalculationError::TooManyDigits);
            }
            has_digit = true;
        } else if next == '.' && !has_point {
            has_point = true;
        } else {
            break;
        }
        chars.next();
    }
    if has_digit {
        Number::new(numerator, denominator)
    } else if chars.peek().is_none() {
        Err(CalculationError::Incomplete)
    } else {
        Err(CalculationError::NotACalculation)
    }
}

impl BinaryOperator {
    const fn from_sign(sign: char) -> Option<Self> {
        match sign {
            '+' => Some(Self::Add),
            '-' | '−' => Some(Self::Subtract),
            '*' | '×' => Some(Self::Multiply),
            '/' | '÷' => Some(Self::Divide),
            _ => None,
        }
    }

    const fn precedence(self) -> u8 {
        match self {
            Self::Add | Self::Subtract => 0,
            Self::Multiply | Self::Divide => 1,
        }
    }
}

impl PendingOperation {
    const fn precedence(self) -> u8 {
        match self {
            Self::Binary { operator, .. } => operator.precedence(),
            Self::Negate => 2,
        }
    }

    fn apply(self, right: Number) -> Result<Number, CalculationError> {
        match self {
            Self::Negate => Ok(right.negated()),
            Self::Binary { left, operator } => match operator {
                BinaryOperator::Add => left.add(right),
                BinaryOperator::Subtract => left.add(right.negated()),
                BinaryOperator::Multiply => left.multiply(right),
                BinaryOperator::Divide => left.divide(right),
            },
        }
    }
}

impl Number {
    fn new(numerator: i128, denominator: i128) -> Result<Self, CalculationError> {
        if denominator == 0 {
            return Err(CalculationError::DivisionByZero);
        }
        let divisor = greatest_common_divisor(numerator.unsigned_abs(), denominator.unsigned_abs());
        let lowest_term = |term: i128| {
            i128::try_from(term.unsigned_abs() / divisor)
                .ok()
                .filter(|term| *term <= MAX_TERM)
                .ok_or(CalculationError::TooManyDigits)
        };
        Ok(Self {
            numerator: lowest_term(numerator)? * numerator.signum() * denominator.signum(),
            denominator: lowest_term(denominator)?,
        })
    }

    fn add(self, other: Self) -> Result<Self, CalculationError> {
        let left = product(self.numerator, other.denominator)?;
        let right = product(other.numerator, self.denominator)?;
        Self::new(
            left.checked_add(right)
                .ok_or(CalculationError::TooManyDigits)?,
            product(self.denominator, other.denominator)?,
        )
    }

    fn multiply(self, other: Self) -> Result<Self, CalculationError> {
        Self::new(
            product(self.numerator, other.numerator)?,
            product(self.denominator, other.denominator)?,
        )
    }

    fn divide(self, divisor: Self) -> Result<Self, CalculationError> {
        Self::new(
            product(self.numerator, divisor.denominator)?,
            product(self.denominator, divisor.numerator)?,
        )
    }

    const fn negated(self) -> Self {
        Self {
            numerator: -self.numerator,
            ..self
        }
    }
}

fn product(a: i128, b: i128) -> Result<i128, CalculationError> {
    a.checked_mul(b).ok_or(CalculationError::TooManyDigits)
}

fn greatest_common_divisor(mut a: u128, mut b: u128) -> u128 {
    while a != 0 {
        (a, b) = (b % a, a);
    }
    b
}

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let magnitude = self.numerator.abs();
        let mut whole = magnitude / self.denominator;
        let mut remainder = magnitude % self.denominator;
        let mut fraction: Vec<u8> = Vec::new();
        let mut has_significant_digit = whole != 0;
        let mut significant_digit_count = 0;
        while remainder != 0 && significant_digit_count < MAX_SIGNIFICANT_FRACTION_DIGITS {
            remainder *= 10;
            let digit = (remainder / self.denominator) as u8;
            remainder %= self.denominator;
            fraction.push(digit);
            has_significant_digit |= digit != 0;
            significant_digit_count += usize::from(has_significant_digit);
        }
        let rounds_up = remainder * 2 >= self.denominator;
        if rounds_up {
            // Each 9 at the end becomes a 0, which we do not write.
            while fraction.pop_if(|digit| *digit == 9).is_some() {}
            match fraction.last_mut() {
                Some(digit) => *digit += 1,
                None => whole += 1,
            }
        }
        while fraction.pop_if(|digit| *digit == 0).is_some() {}
        if self.numerator < 0 {
            f.write_str("-")?;
        }
        write!(f, "{whole}")?;
        if !fraction.is_empty() {
            f.write_str(".")?;
        }
        fraction.iter().try_for_each(|digit| write!(f, "{digit}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(text: &str) -> Result<String, CalculationError> {
        calculate(text).map(|calculation| calculation.value.to_string())
    }

    #[test]
    fn given_calculation_when_calculated_then_exact_result() {
        for (text, expected) in [
            ("2+3*4", "14"),
            ("(2+3)*4", "20"),
            ("10-4-3", "3"),
            ("24/4/3", "2"),
            ("2 * -3", "-6"),
            ("-(1.5 + .5)", "-2"),
            ("+7", "7"),
            ("0.1+0.2", "0.3"),
            ("100.1-100", "0.1"),
            ("1/3*3", "1"),
            ("6 × 7 ÷ 2 − 1", "20"),
            ("1/3", "0.333333333333"),
            ("2/3", "0.666666666667"),
            ("1/3000", "0.000333333333333"),
            ("0.9999999999999", "1"),
            ("1.9999999999996", "2"),
            ("0-0", "0"),
            ("1234567890123+1", "1234567890124"),
        ] {
            assert_eq!(result(text).as_deref(), Ok(expected), "{text}");
        }
    }

    #[test]
    fn given_text_without_a_result_when_calculated_then_reason() {
        use CalculationError::{DivisionByZero, Incomplete, NotACalculation, TooManyDigits};
        let long_number = "9".repeat(40);
        let long_product = ["9999999999"; 5].join("*");
        for (text, expected) in [
            ("", Incomplete),
            ("2+", Incomplete),
            ("(2+3", Incomplete),
            (".", Incomplete),
            ("1+.", Incomplete),
            (".a", NotACalculation),
            (".+1", NotACalculation),
            ("2)", NotACalculation),
            ("()", NotACalculation),
            ("2(3)", NotACalculation),
            ("2 3", NotACalculation),
            ("1.2.3", NotACalculation),
            ("*2", NotACalculation),
            ("two", NotACalculation),
            ("1/0", DivisionByZero),
            ("1/(2-2)", DivisionByZero),
            (long_number.as_str(), TooManyDigits),
            (long_product.as_str(), TooManyDigits),
        ] {
            assert_eq!(result(text), Err(expected), "{text}");
        }
    }

    #[test]
    fn given_many_parentheses_when_calculated_then_result() {
        let depth = 100_000;
        let text = format!("{}1{}", "(".repeat(depth), ")".repeat(depth));
        assert_eq!(result(&text).as_deref(), Ok("1"));
    }

    #[test]
    fn given_number_without_a_binary_operator_when_calculated_then_no_binary_operator() {
        for (text, has_binary_operator) in
            [("5", false), ("-5", false), ("(5)", false), ("5-1", true)]
        {
            assert_eq!(
                calculate(text).unwrap().has_binary_operator,
                has_binary_operator,
                "{text}"
            );
        }
    }
}
