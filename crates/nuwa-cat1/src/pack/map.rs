//! Evaluate only the numeric subset of GCC's -dM output used by the SDK.
//! Unrelated definitions (including function macros) are never expanded.
use crate::Result;
use std::collections::HashMap;

pub struct MemoryMap<'a>(HashMap<&'a str, &'a str>);

impl<'a> MemoryMap<'a> {
    pub fn parse(text: &'a str) -> Self {
        let mut defs = HashMap::new();
        for line in text.lines() {
            if let Some((name, expr)) = line
                .trim()
                .strip_prefix("#define ")
                .and_then(|s| s.trim_start().split_once(char::is_whitespace))
            {
                if defs.insert(name, expr.trim()).is_some() {
                    // Ambiguous values must never determine a flash address.
                    defs.insert(name, "");
                }
            }
        }
        Self(defs)
    }

    pub fn check_product(&self, product: &str) -> Result<()> {
        if self.0.get("PKG_PRODUCT").is_some_and(|p| *p != product) {
            return Err(format!("PKG_PRODUCT does not match {product}"));
        }
        Ok(())
    }

    pub fn value(&self, name: &str) -> Result<u32> {
        let mut budget = 1024;
        self.resolve(name, 0, &mut budget)
            .ok_or_else(|| format!("Missing or invalid memory map definition: {name}"))
    }

    fn resolve(&self, name: &str, depth: usize, budget: &mut usize) -> Option<u32> {
        let mut expr = *self.0.get(name)?;
        let value = self.expression(&mut expr, depth, budget)?;
        expr.trim().is_empty().then_some(value)
    }

    fn expression(&self, text: &mut &str, depth: usize, budget: &mut usize) -> Option<u32> {
        if depth > 32 {
            return None;
        }
        let mut value = 0u32;
        let mut subtract = false;
        loop {
            // Bound both cycles and repeated expansion of the same definitions.
            *budget = budget.checked_sub(1)?;
            *text = text.trim_start();
            let term = if let Some(rest) = text.strip_prefix('(') {
                *text = rest;
                let v = self.expression(text, depth + 1, budget)?;
                *text = text.trim_start().strip_prefix(')')?;
                v
            } else {
                let end = text
                    .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .unwrap_or(text.len());
                let (token, rest) = text.split_at(end);
                *text = rest;
                if let Some(hex) = token
                    .strip_prefix("0x")
                    .or_else(|| token.strip_prefix("0X"))
                {
                    u32::from_str_radix(hex, 16).ok()?
                } else if token.starts_with(|c: char| c.is_ascii_digit()) {
                    // Don't guess the base of a C octal literal.
                    if token.len() > 1 && token.starts_with('0') {
                        return None;
                    }
                    token.parse().ok()?
                } else {
                    self.resolve(token, depth + 1, budget)?
                }
            };
            value = if subtract {
                value.checked_sub(term)?
            } else {
                value.checked_add(term)?
            };
            *text = text.trim_start();
            match text.as_bytes().first() {
                Some(b'+') => subtract = false,
                Some(b'-') => subtract = true,
                _ => return Some(value),
            }
            *text = &text[1..];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_aliases_and_checks_every_expression() {
        let map = MemoryMap::parse(
            "#define APP (SIZE - HEAD - 16 + (ADJUST))\r\n#define SIZE (0X4000)\n\
             #define HEAD 0xa0\n#define ADJUST 0\n#define LOOP (LOOP + 1)\n\
             #define UNDER (1 - 2)\n#define OVER (0xffffffff + 1)\n#define OTHER (2 * 3)\n\
             #define BAD (0x22)unexpected\n#define DUP 1\n#define DUP 2\n#define BROKEN (0x4",
        );
        assert_eq!(map.value("APP").unwrap(), 0x3f50);
        for name in [
            "LOOP", "UNDER", "OVER", "OTHER", "BAD", "DUP", "BROKEN", "UNKNOWN",
        ] {
            assert!(map.value(name).is_err(), "{name}");
        }
    }
}
