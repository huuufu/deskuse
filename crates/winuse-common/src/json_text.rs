//! Changes in JSON files that belong to a person or to another program. Only what changes is
//! written: the order, the layout, and everything that this program does not know stay as they
//! are, letter by letter.

use std::fmt;
use std::ops::Range;

use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::value::RawValue;
use serde_json::{json, Value};

/// The members of a JSON object with the text of their values, in the order of the file.
struct Members<'a>(Vec<(String, &'a RawValue)>);

impl<'de: 'a, 'a> Deserialize<'de> for Members<'a> {
    fn deserialize<D: Deserializer<'de>>(json: D) -> Result<Self, D::Error> {
        struct Reader;
        impl<'de> Visitor<'de> for Reader {
            type Value = Vec<(String, &'de RawValue)>;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("an object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut members = Vec::new();
                while let Some(member) = map.next_entry()? {
                    members.push(member);
                }
                Ok(members)
            }
        }
        json.deserialize_map(Reader).map(Self)
    }
}

/// The names of an object's members and the places of their values in `whole`.
fn members(whole: &str, object: &Range<usize>) -> serde_json::Result<Vec<(String, Range<usize>)>> {
    let Members(all) = serde_json::from_str(&whole[object.clone()])?;
    let place = |value: &RawValue| {
        let start = value.get().as_ptr() as usize - whole.as_ptr() as usize;
        start..start + value.get().len()
    };
    Ok(all
        .into_iter()
        .map(|(name, value)| (name, place(value)))
        .collect())
}

/// The space at the beginning of the line in which `at` is.
fn indent_of(whole: &str, at: usize) -> &str {
    let line = whole[..at].rsplit('\n').next().unwrap_or_default();
    &line[..line.len() - line.trim_start().len()]
}

/// The end of a line in this file.
fn line_end(whole: &str) -> &'static str {
    match whole.contains("\r\n") {
        true => "\r\n",
        false => "\n",
    }
}

/// A value of several lines, for a place in `whole` whose own line begins with `indent`.
fn pretty(whole: &str, value: &Value, indent: &str) -> serde_json::Result<String> {
    let next = [line_end(whole), indent].concat();
    Ok(serde_json::to_string_pretty(value)?.replace('\n', &next))
}

/// `text`, a JSON object, with `value` at `path`. What is not there yet is added in front of
/// the other members, laid out like them.
pub fn json_with(text: &str, path: &[&str], value: &Value) -> serde_json::Result<String> {
    change(text, 0..text.len(), path, value)
}

fn change(
    whole: &str,
    object: Range<usize>,
    path: &[&str],
    value: &Value,
) -> serde_json::Result<String> {
    let [name, below @ ..] = path else {
        return pretty(whole, value, "");
    };
    let members = members(whole, &object)?;
    if let Some((_, at)) = members.iter().rev().find(|(known, _)| known == name) {
        if !below.is_empty() {
            return change(whole, at.clone(), below, value);
        }
        let new = pretty(whole, value, indent_of(whole, at.start))?;
        return Ok([&whole[..at.start], &new, &whole[at.end..]].concat());
    }
    let nested = below
        .iter()
        .rev()
        .fold(value.clone(), |inner, name| json!({ *name: inner }));
    let key = serde_json::to_string(name)?;
    let brace = object.start + whole[object].find('{').unwrap_or_default();
    let (start, rest) = whole.split_at(brace + 1);
    let space = &rest[..rest.len() - rest.trim_start().len()];
    if members.is_empty() {
        let outer = indent_of(whole, brace);
        let inner = format!("{outer}  ");
        let new = pretty(whole, &nested, &inner)?;
        let (rest, end) = (rest.trim_start(), line_end(whole));
        return Ok(format!("{start}{end}{inner}{key}: {new}{end}{outer}{rest}"));
    }
    let new = match space.rsplit_once('\n') {
        Some((_, indent)) => pretty(whole, &nested, indent)?,
        None => serde_json::to_string(&nested)?,
    };
    Ok(format!("{start}{space}{key}: {new},{rest}"))
}

/// `text`, a JSON object, without what is at `path`. `None` when there is nothing.
pub fn json_without(text: &str, path: &[&str]) -> serde_json::Result<Option<String>> {
    let mut object = 0..text.len();
    let Some((name, above)) = path.split_last() else {
        return Ok(None);
    };
    for name in above {
        let members = members(text, &object)?;
        let Some((_, at)) = members.into_iter().rev().find(|(known, _)| known == name) else {
            return Ok(None);
        };
        object = at;
    }
    let brace = object.start + text[object.clone()].find('{').unwrap_or_default() + 1;
    let members = members(text, &object)?;
    let Some(n) = members.iter().rposition(|(known, _)| known == name) else {
        return Ok(None);
    };
    let end = members[n].1.end;
    let cut = if n > 0 {
        // With the comma in front of it.
        members[n - 1].1.end..end
    } else if members.len() > 1 {
        // With the comma behind it, up to the next name.
        let comma = end + text[end..].find(',').unwrap_or_default() + 1;
        let space = text[brace..].len() - text[brace..].trim_start().len();
        let next = text[comma..].len() - text[comma..].trim_start().len();
        brace + space..comma + next
    } else {
        // The last one takes the space around it along.
        let space = text[end..].len() - text[end..].trim_start().len();
        brace..end + space
    };
    Ok(Some([&text[..cut.start], &text[cut.end..]].concat()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "{\n    // no\n}";

    #[test]
    fn a_member_is_added_and_everything_else_stays() {
        let entry = json!({"command": "a.exe", "args": ["serve"]});
        let path = ["mcpServers", "deskuse"];
        assert_eq!(
            json_with("{}", &path, &entry).unwrap(),
            r#"{
  "mcpServers": {
    "deskuse": {
      "args": [
        "serve"
      ],
      "command": "a.exe"
    }
  }
}"#
        );
        let theirs = "{\n\t\"mcpServers\": {\n\t\t\"other\": { \"url\": \"x\" }\n\t},\n\t\"theme\" : 1.0\n}\n";
        let both = json_with(theirs, &path, &json!({"command": "a.exe"})).unwrap();
        assert_eq!(
            both,
            "{\n\t\"mcpServers\": {\n\t\t\"deskuse\": {\n\t\t  \"command\": \"a.exe\"\n\t\t},\n\t\t\"other\": { \"url\": \"x\" }\n\t},\n\t\"theme\" : 1.0\n}\n"
        );
        // Again, with another value, and out again.
        let again = json_with(&both, &path, &json!({"command": "b.exe"})).unwrap();
        assert_eq!(again, both.replace("a.exe", "b.exe"));
        assert_eq!(json_without(&again, &path).unwrap().unwrap(), theirs);
        assert_eq!(json_without(theirs, &path).unwrap(), None);
        assert_eq!(json_without("{}", &path).unwrap(), None);

        // A file with the line ends of Windows keeps them.
        let windows = both.replace('\n', "\r\n");
        let theirs = theirs.replace('\n', "\r\n");
        let changed = json_with(&theirs, &path, &json!({"command": "a.exe"}));
        assert_eq!(changed.unwrap(), windows);

        let line = r#"{"a": 1, "b": {"c": [1, 2]}}"#;
        assert_eq!(
            json_with(line, &["b", "d"], &json!({"e": 2})).unwrap(),
            r#"{"a": 1, "b": {"d": {"e":2},"c": [1, 2]}}"#
        );
        assert_eq!(
            json_without(line, &["a"]).unwrap().unwrap(),
            r#"{"b": {"c": [1, 2]}}"#
        );
        assert_eq!(json_without(line, &["b"]).unwrap().unwrap(), r#"{"a": 1}"#);
        assert_eq!(
            json_without(line, &["b", "c"]).unwrap().unwrap(),
            r#"{"a": 1, "b": {}}"#
        );
        // What cannot be read is not touched.
        assert!(json_with(FILE, &path, &entry).is_err());
        assert!(json_with("[1]", &path, &entry).is_err());
        assert!(json_with("{\"mcpServers\": 5}", &path, &entry).is_err());
    }
}
