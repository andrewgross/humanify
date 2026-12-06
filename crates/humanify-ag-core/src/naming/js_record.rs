//! `record[key]` for the naming stage's `Record<string, string>` inputs
//! (`priorNameHints`, `previousAttempt`, `suggestedNames`) — the one owner
//! of the question for the naming stage: the OWN value, never an inherited
//! one.
//!
//! A bare JS `record[key]` falls through to `Object.prototype`: a binding
//! named `toString` with no hint of its own would be told its prior name was
//! `function toString() { [native code] }`, and a module identifier named
//! `hasOwnProperty` would crash the prompt build. This module reads the own
//! entry only.

use std::borrow::Cow;

use humanify_ag_model::llm::StrMap;

/// The own value, else None. A present-but-empty own value is
/// `Some("")` — callers that test truthiness check emptiness themselves.
pub fn get<'a>(record: &'a StrMap, key: &str) -> Option<Cow<'a, str>> {
    record
        .0
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| Cow::Borrowed(v.as_str()))
}

/// The own value when it is truthy: a non-empty own string.
pub fn get_truthy<'a>(record: &'a StrMap, key: &str) -> Option<Cow<'a, str>> {
    get(record, key).filter(|v| !v.is_empty())
}

#[cfg(test)]
mod js_record_test;
