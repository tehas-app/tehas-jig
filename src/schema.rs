//! A jig's spec schema: a small typed list of fields in TOML.
//!
//! ```toml
//! [fields.name]
//! type = "ident"
//! doc = "the target's name"
//! ```
//!
//! Types: ident, string, bool, int, enum, list, path, date (`YYYY-MM-DD`).
//! A field may have a `default`, an `example` (for `show`), `values` (enum,
//! or a list of enum), `of` (a list's item type) and `min`/`max` (int). A
//! field with no default must be given, unless it is `optional`: then a
//! template tests it with `is defined`.

use std::collections::BTreeMap;

use serde::Deserialize;
use toml::Value;

use crate::util::check_rel;

#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Ty {
    Ident,
    String,
    Bool,
    Int,
    Enum,
    List,
    Path,
    Date,
}

impl Ty {
    pub fn word(self) -> &'static str {
        match self {
            Ty::Ident => "ident",
            Ty::String => "string",
            Ty::Bool => "bool",
            Ty::Int => "int",
            Ty::Enum => "enum",
            Ty::List => "list",
            Ty::Path => "path",
            Ty::Date => "date",
        }
    }
}

#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Field {
    #[serde(rename = "type")]
    pub ty: Ty,
    #[serde(default)]
    pub doc: String,
    #[serde(default)]
    pub default: Option<Value>,
    #[serde(default)]
    pub example: Option<Value>,
    #[serde(default)]
    pub values: Vec<String>,
    #[serde(default)]
    pub of: Option<Ty>,
    #[serde(default)]
    pub min: Option<i64>,
    #[serde(default)]
    pub max: Option<i64>,
    #[serde(default)]
    pub optional: bool,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Schema {
    pub fields: BTreeMap<String, Field>,
}

impl Schema {
    pub fn parse(text: &str) -> Result<Schema, String> {
        let s: Schema = toml::from_str(text).map_err(|e| e.to_string())?;
        for (name, f) in &s.fields {
            ident(name).map_err(|e| format!("field {name}: {e}"))?;
            match f.ty {
                Ty::Enum if f.values.is_empty() => {
                    return Err(format!("field {name}: an enum needs values"));
                }
                Ty::List => match f.of {
                    None => return Err(format!("field {name}: a list needs `of`")),
                    Some(Ty::List) => {
                        return Err(format!("field {name}: a list of lists is not allowed"));
                    }
                    Some(Ty::Enum) if f.values.is_empty() => {
                        return Err(format!("field {name}: a list of enum needs values"));
                    }
                    _ => {}
                },
                _ if f.of.is_some() => {
                    return Err(format!("field {name}: only a list has `of`"));
                }
                _ => {}
            }
            if f.optional && f.default.is_some() {
                return Err(format!("field {name}: optional or a default, not both"));
            }
            for (what, v) in [("default", &f.default), ("example", &f.example)] {
                if let Some(v) = v {
                    check(f, v).map_err(|e| format!("field {name}: its {what}: {e}"))?;
                }
            }
        }
        Ok(s)
    }

    /// The spec with every field: given, or its default. Refuses unknown
    /// fields, missing fields and wrong values, naming each.
    pub fn validate(&self, spec: &toml::Table) -> Result<BTreeMap<String, Value>, Vec<String>> {
        let mut errs = Vec::new();
        for k in spec.keys() {
            if !self.fields.contains_key(k) {
                errs.push(format!(
                    "{k}: no such field; the fields are {}",
                    self.fields.keys().cloned().collect::<Vec<_>>().join(", ")
                ));
            }
        }
        let mut out = BTreeMap::new();
        for (name, f) in &self.fields {
            match spec.get(name).or(f.default.as_ref()) {
                None if f.optional => {}
                None => errs.push(format!("{name}: missing; it is a {}", describe(f))),
                Some(v) => match check(f, v) {
                    Ok(()) => {
                        out.insert(name.clone(), v.clone());
                    }
                    Err(e) => errs.push(format!("{name}: {e}")),
                },
            }
        }
        if errs.is_empty() { Ok(out) } else { Err(errs) }
    }

    /// A value from `--set name=raw`. On a list field it is one item.
    pub fn parse_set(&self, name: &str, raw: &str) -> Result<Value, String> {
        let f = self.fields.get(name).ok_or_else(|| {
            format!(
                "{name}: no such field; the fields are {}",
                self.fields.keys().cloned().collect::<Vec<_>>().join(", ")
            )
        })?;
        let ty = if f.ty == Ty::List {
            f.of.unwrap_or(Ty::String)
        } else {
            f.ty
        };
        Ok(match ty {
            Ty::Bool => match raw {
                "true" => Value::Boolean(true),
                "false" => Value::Boolean(false),
                _ => return Err(format!("{name}: {raw:?} is not true or false")),
            },
            Ty::Int => Value::Integer(
                raw.parse::<i64>()
                    .map_err(|_| format!("{name}: {raw:?} is not a whole number"))?,
            ),
            _ => Value::String(raw.to_string()),
        })
    }
}

pub fn describe(f: &Field) -> String {
    let t = match f.ty {
        Ty::Enum => format!("enum, one of {}", f.values.join(", ")),
        Ty::List => format!("list of {}", f.of.map_or("?", Ty::word)),
        t => t.word().to_string(),
    };
    if f.optional { t + ", optional" } else { t }
}

fn check(f: &Field, v: &Value) -> Result<(), String> {
    check_ty(f.ty, f, v)
}

fn check_ty(ty: Ty, f: &Field, v: &Value) -> Result<(), String> {
    match (ty, v) {
        (Ty::Ident, Value::String(s)) => ident(s),
        (Ty::String, Value::String(_)) => Ok(()),
        (Ty::Bool, Value::Boolean(_)) => Ok(()),
        (Ty::Int, Value::Integer(i)) => {
            if f.min.is_some_and(|m| *i < m) || f.max.is_some_and(|m| *i > m) {
                Err(format!(
                    "{i} is outside {}..={}",
                    f.min.map_or("".into(), |m| m.to_string()),
                    f.max.map_or("".into(), |m| m.to_string())
                ))
            } else {
                Ok(())
            }
        }
        (Ty::Enum, Value::String(s)) => {
            if f.values.iter().any(|x| x == s) {
                Ok(())
            } else {
                Err(format!("{s:?} is not one of {}", f.values.join(", ")))
            }
        }
        (Ty::Path, Value::String(s)) => check_rel(s),
        (Ty::Date, Value::String(s)) => date(s),
        (Ty::List, Value::Array(items)) => {
            let of = f.of.unwrap_or(Ty::String);
            for (i, item) in items.iter().enumerate() {
                check_ty(of, f, item).map_err(|e| format!("item {i}: {e}"))?;
            }
            Ok(())
        }
        (t, v) => Err(format!("{v} is not a {}", t.word())),
    }
}

/// A calendar date, `YYYY-MM-DD`, that exists.
pub fn date(s: &str) -> Result<(), String> {
    let bad = || format!("{s:?} is not a date written YYYY-MM-DD");
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return Err(bad());
    }
    let num = |r: std::ops::Range<usize>| -> Result<u32, String> {
        let t = &s[r];
        if t.bytes().all(|c| c.is_ascii_digit()) {
            t.parse().map_err(|_| bad())
        } else {
            Err(bad())
        }
    };
    let (y, m, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return Err(bad()),
    };
    if d == 0 || d > days {
        return Err(bad());
    }
    Ok(())
}

/// An identifier: a lowercase letter, then lowercase letters, digits, `_`
/// or `-`.
pub fn ident(s: &str) -> Result<(), String> {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() => {}
        _ => return Err(format!("{s:?} must start with a lowercase letter")),
    }
    if chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-') {
        Ok(())
    } else {
        Err(format!(
            "{s:?} may hold only lowercase letters, digits, _ and -"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schema() -> Schema {
        Schema::parse(
            r#"
            [fields.name]
            type = "ident"
            [fields.count]
            type = "int"
            min = 1
            max = 3
            default = 1
            [fields.kind]
            type = "enum"
            values = ["a", "b"]
            default = "a"
            [fields.lines]
            type = "list"
            of = "string"
            default = []
            [fields.at]
            type = "path"
            default = "x/y"
            "#,
        )
        .unwrap()
    }

    fn table(s: &str) -> toml::Table {
        toml::from_str(s).unwrap()
    }

    #[test]
    fn defaults_fill_in() {
        let v = schema().validate(&table("name = \"day_book\"")).unwrap();
        assert_eq!(v["count"], Value::Integer(1));
        assert_eq!(v["kind"], Value::String("a".into()));
        assert_eq!(v.len(), 5);
    }

    #[test]
    fn each_wrong_field_is_named() {
        let errs = schema()
            .validate(&table(
                "name = \"Day\"\ncount = 9\nkind = \"c\"\nat = \"../x\"\nextra = 1",
            ))
            .unwrap_err();
        let all = errs.join("\n");
        for word in [
            "extra: no such field",
            "name:",
            "count: 9 is outside",
            "kind:",
            "at:",
        ] {
            assert!(all.contains(word), "{word} not in {all}");
        }
    }

    #[test]
    fn missing_field_says_its_type() {
        let errs = schema().validate(&table("")).unwrap_err();
        assert_eq!(errs, vec!["name: missing; it is a ident".to_string()]);
    }

    #[test]
    fn schema_refuses_a_bad_default() {
        let e = Schema::parse("[fields.k]\ntype = \"enum\"\nvalues = [\"a\"]\ndefault = \"b\"")
            .unwrap_err();
        assert!(e.contains("its default"), "{e}");
    }

    #[test]
    fn set_parses_by_type() {
        let s = schema();
        assert_eq!(s.parse_set("count", "2").unwrap(), Value::Integer(2));
        assert!(s.parse_set("count", "two").is_err());
        assert_eq!(
            s.parse_set("lines", "a, b").unwrap(),
            Value::String("a, b".into())
        );
        assert!(s.parse_set("nope", "x").is_err());
    }

    #[test]
    fn dates_must_exist() {
        assert!(date("2026-12-14").is_ok());
        assert!(date("2026-02-28").is_ok());
        assert!(date("2028-02-29").is_ok());
        assert!(date("2000-02-29").is_ok());
        for bad in [
            "2026-02-29",
            "2100-02-29",
            "2026-04-31",
            "2026-12-32",
            "2026/12-14",
            "2026-12/14",
            "2026-13-01",
            "2026-1-01",
            "26-12-14",
            "2026-12-00",
            "2026-12-1x",
        ] {
            assert!(date(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn optional_may_be_left_out() {
        let s = Schema::parse(
            "[fields.name]\ntype = \"ident\"\n[fields.until]\ntype = \"date\"\noptional = true\n",
        )
        .unwrap();
        let v = s.validate(&table("name = \"x\"")).unwrap();
        assert!(!v.contains_key("until"));
        assert!(
            s.validate(&table("name = \"x\"\nuntil = \"soon\""))
                .is_err()
        );
        assert!(
            Schema::parse("[fields.a]\ntype = \"int\"\noptional = true\ndefault = 1\n").is_err()
        );
    }
}
