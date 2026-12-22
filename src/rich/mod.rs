pub mod dictionary;
pub mod knowledge;
pub mod overview;
pub mod weather;

use std::fmt::Write;

use serde::{Deserialize, Serialize};

use crate::ui::{icon::Icon, view};

type Detector = fn(&str) -> Option<String>;

const EXPRESSION_LIMIT: usize = 256;

#[derive(Deserialize, Serialize, Clone, Copy)]
#[serde(default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Independent Rich Result settings"
)]
pub struct Tools {
    pub calculator: bool,
    pub conversion: bool,
    pub timer: bool,
    pub color: bool,
}

impl Default for Tools {
    fn default() -> Self {
        Self {
            calculator: true,
            conversion: true,
            timer: true,
            color: true,
        }
    }
}

pub fn render_with(query: &str, tools: Tools) -> Option<String> {
    let query = query.trim();
    if query.len() > EXPRESSION_LIMIT {
        return None;
    }
    let detectors: [(bool, Detector); 4] = [
        (tools.color, color),
        (tools.timer, timer),
        (tools.conversion, conversion),
        (tools.calculator, calculator),
    ];
    detectors
        .into_iter()
        .find_map(|(enabled, detect)| if enabled { detect(query) } else { None })
}

fn card(icon: Icon, title: &str, content: &str) -> String {
    format!(
        "<section class=\"rich-card\"><p class=\"rich-kicker\">Rich Result</p><h2 class=\"icon-label\">{icon}{title}</h2>{content}</section>"
    )
}

fn color(query: &str) -> Option<String> {
    let lower = query.to_ascii_lowercase();
    let value = if lower == "color picker" || lower == "colour picker" {
        "#3b82f6".to_owned()
    } else {
        let hex = lower
            .strip_prefix("color ")
            .or_else(|| lower.strip_prefix("colour "))
            .unwrap_or(&lower)
            .trim();
        let digits = hex.strip_prefix('#')?;
        if !digits.bytes().all(|ch| ch.is_ascii_hexdigit()) {
            return None;
        }
        match digits.len() {
            3 => format!(
                "#{}",
                digits.chars().flat_map(|ch| [ch, ch]).collect::<String>()
            ),
            6 => hex.to_owned(),
            _ => return None,
        }
    };
    Some(card(
        Icon::Palette,
        "Color picker",
        &format!(
            r#"<div data-rich-color><div class="rich-color-controls" hidden><div data-color-field role="group" tabindex="0" aria-label="Saturation and brightness" aria-describedby="color-keyboard"><span aria-hidden="true"></span></div><span id="color-keyboard" class="sr-only">Arrow keys adjust saturation and brightness.</span><label>Hue <input data-color-hue type="range" min="0" max="359" value="0"></label></div><div class="rich-color-value"><svg aria-hidden="true" focusable="false" data-color-preview><rect width="100%" height="100%" fill="{value}"/></svg><label>Hex <input data-color-hex value="{value}" maxlength="7" spellcheck="false" autocomplete="off" readonly></label></div><p role="status" data-color-status></p></div>"#,
        ),
    ))
}

fn timer(query: &str) -> Option<String> {
    let lower = query.to_ascii_lowercase();
    let mut parts = lower.split_whitespace();
    let stopwatch = match parts.next()? {
        "stopwatch" if parts.clone().next().is_none() => true,
        "timer" => false,
        _ => return None,
    };
    let (title, seconds, duration) = if stopwatch {
        ("Stopwatch", 0, String::new())
    } else {
        let seconds = match parts.next() {
            None => 300,
            Some(number) => {
                let multiplier = match parts.next()? {
                    "s" | "sec" | "secs" | "second" | "seconds" => 1,
                    "m" | "min" | "mins" | "minute" | "minutes" => 60,
                    "h" | "hr" | "hrs" | "hour" | "hours" => 3600,
                    _ => return None,
                };
                number.parse::<u64>().ok()?.checked_mul(multiplier)?
            }
        };
        if parts.next().is_some() || !(1..=604_800).contains(&seconds) {
            return None;
        }
        (
            "Timer",
            seconds,
            format!(
                r#"<label>Duration (seconds)<input data-timer-duration type="number" min="1" max="604800" step="1" value="{seconds}"></label>"#
            ),
        )
    };
    Some(card(
        Icon::Clock,
        title,
        &format!(
            r#"<div data-rich-timer="{seconds}">{duration}<p class="rich-value" role="timer" aria-label="{title}">{}</p><div class="rich-actions"><button type="button" data-timer-start>Start</button><button type="button" data-timer-pause>Pause</button><button type="button" data-timer-reset>Reset</button></div><p role="status" data-timer-status></p></div>"#,
            timer_display(seconds)
        ),
    ))
}

fn timer_display(seconds: u64) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dimension {
    Length,
    Weight,
    Time,
    Temperature,
}

fn unit(name: &str) -> Option<(Dimension, f64, f64)> {
    let (dimension, scale, offset) = match name {
        "mm" | "millimeter" | "millimeters" | "millimetre" | "millimetres" => {
            (Dimension::Length, 0.001, 0.0)
        }
        "cm" | "centimeter" | "centimeters" | "centimetre" | "centimetres" => {
            (Dimension::Length, 0.01, 0.0)
        }
        "m" | "meter" | "meters" | "metre" | "metres" => (Dimension::Length, 1.0, 0.0),
        "km" | "kilometer" | "kilometers" | "kilometre" | "kilometres" => {
            (Dimension::Length, 1000.0, 0.0)
        }
        "in" | "inch" | "inches" => (Dimension::Length, 0.0254, 0.0),
        "ft" | "foot" | "feet" => (Dimension::Length, 0.3048, 0.0),
        "yd" | "yard" | "yards" => (Dimension::Length, 0.9144, 0.0),
        "mi" | "mile" | "miles" => (Dimension::Length, 1609.344, 0.0),
        "mg" => (Dimension::Weight, 0.000_001, 0.0),
        "g" | "gram" | "grams" => (Dimension::Weight, 0.001, 0.0),
        "kg" | "kilogram" | "kilograms" => (Dimension::Weight, 1.0, 0.0),
        "oz" | "ounce" | "ounces" => (Dimension::Weight, 0.028_349_523_125, 0.0),
        "lb" | "lbs" | "pound" | "pounds" => (Dimension::Weight, 0.453_592_37, 0.0),
        "s" | "sec" | "second" | "seconds" => (Dimension::Time, 1.0, 0.0),
        "min" | "minute" | "minutes" => (Dimension::Time, 60.0, 0.0),
        "h" | "hr" | "hour" | "hours" => (Dimension::Time, 3600.0, 0.0),
        "day" | "days" => (Dimension::Time, 86_400.0, 0.0),
        "c" | "celsius" | "°c" => (Dimension::Temperature, 1.0, 0.0),
        "f" | "fahrenheit" | "°f" => (Dimension::Temperature, 5.0 / 9.0, -32.0),
        "k" | "kelvin" => (Dimension::Temperature, 1.0, -273.15),
        _ => return None,
    };
    Some((dimension, scale, offset))
}

fn conversion(query: &str) -> Option<String> {
    let lower = query.to_lowercase();
    let mut parts = lower.split_whitespace();
    let first = parts.next()?;
    let first = if first == "convert" {
        parts.next()?
    } else {
        first
    };
    let difference = first == "difference" || first == "delta";
    let number = if difference { parts.next()? } else { first }
        .parse::<f64>()
        .ok()?;
    let source = parts.next()?;
    if !matches!(parts.next()?, "to" | "in") {
        return None;
    }
    let target = parts.next()?;
    if parts.next().is_some() || !number.is_finite() {
        return None;
    }
    let (source_dimension, source_scale, source_offset) = unit(source)?;
    let (target_dimension, target_scale, target_offset) = unit(target)?;
    if source_dimension != target_dimension {
        return None;
    }
    let result = if difference {
        number * source_scale / target_scale
    } else {
        (number + source_offset) * source_scale / target_scale - target_offset
    };
    if !result.is_finite() {
        return None;
    }
    let units: &[&str] = match source_dimension {
        Dimension::Length => &["mm", "cm", "m", "km", "in", "ft", "yd", "mi"],
        Dimension::Weight => &["mg", "g", "kg", "oz", "lb"],
        Dimension::Time => &["s", "min", "h", "day"],
        Dimension::Temperature => &["c", "f", "k"],
    };
    let options = |selected: &str| {
        let selected_unit = unit(selected);
        units.iter().fold(String::new(), |mut html, name| {
            let (_, scale, offset) = unit(name).expect("canonical unit");
            let selected = if Some((source_dimension, scale, offset)) == selected_unit { " selected" } else { "" };
            write!(html, "<option value=\"{name}\" data-scale=\"{scale}\" data-offset=\"{offset}\"{selected}>{name}</option>").expect("write to string");
            html
        })
    };
    Some(card(
        Icon::Convert,
        "Unit conversion",
        &format!(
            "<div data-rich-conversion><label>Amount <input data-conversion-amount type=\"number\" step=\"any\" value=\"{number}\"></label><label>From <select data-conversion-from>{}</select></label><label>To <select data-conversion-to>{}</select></label><label><input data-conversion-difference type=\"checkbox\" {}> Difference</label><p class=\"rich-value\">{} {target}</p><p role=\"status\" data-conversion-status></p></div>",
            options(source),
            options(target),
            if difference { "checked" } else { "" },
            format_number(result)
        ),
    ))
}

fn format_number(value: f64) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    if value.abs() < 0.000_000_000_1 || value.abs() >= 1e15 {
        return format!("{value:.10e}");
    }
    format!("{value:.10}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

struct Parser<'a> {
    input: &'a str,
}

impl Parser<'_> {
    fn take(&mut self, token: &str) -> bool {
        self.input = self.input.trim_start_matches(' ');
        if let Some(rest) = self.input.strip_prefix(token) {
            self.input = rest;
            true
        } else {
            false
        }
    }

    fn expression(&mut self) -> Option<f64> {
        let mut value = self.term()?;
        loop {
            if self.take("+") {
                value += self.term()?;
            } else if self.take("-") {
                value -= self.term()?;
            } else {
                return Some(value);
            }
            if !value.is_finite() {
                return None;
            }
        }
    }

    fn term(&mut self) -> Option<f64> {
        let mut value = self.factor()?;
        loop {
            if self.take("*") {
                value *= self.factor()?;
            } else if self.take("/") {
                value /= self.factor()?;
            } else {
                return Some(value);
            }
            if !value.is_finite() {
                return None;
            }
        }
    }

    fn factor(&mut self) -> Option<f64> {
        if self.take("+") {
            return self.factor();
        }
        if self.take("-") {
            return Some(-self.factor()?);
        }
        let mut value = if self.take("(") {
            let value = self.expression()?;
            self.take(")").then_some(value)?
        } else {
            self.number()?
        };
        if self.take("%") {
            value /= 100.0;
            if self.take("of ") {
                value *= self.factor()?;
            }
        }
        value.is_finite().then_some(value)
    }

    fn number(&mut self) -> Option<f64> {
        let start = self.input;
        self.digits();
        if let Some(rest) = self.input.strip_prefix('.') {
            self.input = rest;
            self.digits();
        }
        if let Some(rest) = self.input.strip_prefix('e') {
            self.input = rest.strip_prefix(['+', '-']).unwrap_or(rest);
            self.digits();
        }
        start[..start.len() - self.input.len()].parse().ok()
    }

    fn digits(&mut self) {
        self.input = self
            .input
            .trim_start_matches(|ch: char| ch.is_ascii_digit());
    }
}

fn arithmetic(input: &str) -> Option<f64> {
    let mut parser = Parser { input };
    let value = parser.expression()?;
    parser.input.is_empty().then_some(value)
}

fn calculate(query: &str) -> Option<(f64, &str)> {
    let query = query.trim();
    if query.len() > EXPRESSION_LIMIT {
        return None;
    }
    let normalized = query
        .trim_end_matches('?')
        .split_ascii_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
        .replace(['×', 'x'], "*")
        .replace('÷', "/")
        .replace('−', "-");
    let input = normalized.strip_prefix("what is ").unwrap_or(&normalized);
    if let Some((part, whole)) = input.split_once(" is what % of ") {
        let ratio = arithmetic(part)? / arithmetic(whole)? * 100.0;
        ratio.is_finite().then_some((ratio, "%"))
    } else {
        Some((arithmetic(input)?, ""))
    }
}

fn calculator(query: &str) -> Option<String> {
    let (expression, result) = if query.eq_ignore_ascii_case("calculator") {
        ("", String::new())
    } else {
        if !query.contains(['+', '-', '*', '/', '%', 'x', 'X', '×', '÷', '−']) {
            return None;
        }
        let (value, suffix) = calculate(query)?;
        (query, format!("{}{suffix}", format_number(value)))
    };
    let mut keys = String::new();
    for key in [
        "C", "(", ")", "⌫", "7", "8", "9", "÷", "4", "5", "6", "×", "1", "2", "3", "−", "0", ".",
        "%", "+", "=",
    ] {
        let label = match key {
            "C" => r#" aria-label="Clear""#,
            "⌫" => r#" aria-label="Backspace""#,
            "÷" => r#" aria-label="Divide""#,
            "×" => r#" aria-label="Multiply""#,
            "−" => r#" aria-label="Subtract""#,
            "=" => r#" aria-label="Calculate""#,
            _ => "",
        };
        write!(
            keys,
            r#"<button type="button" data-calc-key="{key}"{label}>{key}</button>"#
        )
        .expect("write to string");
    }
    Some(card(
        Icon::Calculator,
        "Calculator",
        &format!(
            r#"<div data-rich-calculator><div class="rich-calc-display"><label>Expression<input data-calc-expression value="{}" maxlength="{EXPRESSION_LIMIT}" spellcheck="false" autocomplete="off"></label><output class="rich-value" aria-label="Result">{result}</output><p role="status" data-calc-status></p></div><div class="rich-keypad">{keys}</div></div>"#,
            view::escape(expression)
        ),
    ))
}

#[cfg(all(test, prism_local_tests))]
mod tests {
    include!("../../tests/rust/rich.rs");
}
