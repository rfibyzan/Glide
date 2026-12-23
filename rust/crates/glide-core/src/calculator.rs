//! Sums typed into the search box: `2+3*4`, or anything after `=`.

const DIGITS: i32 = 15;

/// What to show for a query that is a sum; `None` for any other.
pub fn answer(query: &str) -> Option<String> {
    let expression = match query.strip_prefix('=') {
        Some(expression) => expression,
        None if query.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '(') => query,
        None => return None,
    };

    match evaluate(expression) {
        Ok(value) if !value.is_nan() => Some(format(value)),
        Ok(_) | Err(Problem::DividedByZero) => Some("Cannot divide by zero".to_owned()),
        Err(Problem::Malformed) => None,
    }
}

#[derive(Debug, PartialEq)]
enum Problem {
    Malformed,
    DividedByZero,
}

type Value = Result<f64, Problem>;

fn evaluate(expression: &str) -> Value {
    let mut parser = Parser { rest: expression };
    let value = parser.sum()?;
    if parser.next().is_none() { Ok(value) } else { Err(Problem::Malformed) }
}

struct Parser<'a> {
    rest: &'a str,
}

impl Parser<'_> {
    /// The next character that is not a space, left in place.
    fn next(&mut self) -> Option<char> {
        self.rest = self.rest.trim_start();
        self.rest.chars().next()
    }

    fn take(&mut self, wanted: char) -> bool {
        let found = self.next() == Some(wanted);

        if found {
            self.rest = &self.rest[wanted.len_utf8()..];
        }

        found
    }

    fn sum(&mut self) -> Value {
        let mut value = self.product()?;

        loop {
            if self.take('+') {
                value += self.product()?;
            } else if self.take('-') {
                value -= self.product()?;
            } else {
                return Ok(value);
            }
        }
    }

    fn product(&mut self) -> Value {
        let mut value = self.factor()?;

        loop {
            if self.take('*') {
                value *= self.factor()?;
            } else if self.take('/') {
                let divisor = self.factor()?;

                if divisor == 0.0 {
                    return Err(Problem::DividedByZero);
                }

                value /= divisor;
            } else {
                return Ok(value);
            }
        }
    }

    fn factor(&mut self) -> Value {
        if self.take('(') {
            let value = self.sum()?;
            return if self.take(')') { Ok(value) } else { Err(Problem::Malformed) };
        }

        if self.take('-') {
            return Ok(-self.factor()?);
        }

        let end = self.rest.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(self.rest.len());
        let (number, rest) = self.rest.split_at(end);
        self.rest = rest;
        number.parse().map_err(|_| Problem::Malformed)
    }
}

/// Whole numbers in full, others with 15 digits, as .NET's `G15` writes them.
fn format(value: f64) -> String {
    if value == value.floor() && value.abs() < 1e12 {
        return (value as i64).to_string();
    }

    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }

    let scientific = format!("{value:.*e}", DIGITS as usize - 1);
    let (digits, exponent) = scientific.split_once('e').expect("the format has an exponent");
    let exponent: i32 = exponent.parse().expect("the exponent is a number");

    if (-4..DIGITS).contains(&exponent) {
        let fixed = format!("{value:.*}", (DIGITS - 1 - exponent) as usize);
        return without_zeros(&fixed).to_owned();
    }

    let sign = if exponent < 0 { '-' } else { '+' };
    format!("{}E{sign}{:02}", without_zeros(digits), exponent.abs())
}

fn without_zeros(number: &str) -> &str {
    if number.contains('.') { number.trim_end_matches('0').trim_end_matches('.') } else { number }
}
