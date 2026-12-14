//! Small builders and a path reader for the harness's JSON records.

use crate::json::js::{JsObject, JsValue};

/// The version label cards carry (`scorerVersion`): 8 is the diff
/// labeller that follows an import binding to the declaration it reads,
/// knows code the input moved to another chunk and code of another
/// chunk a stretch had to pass on the way, does not read a stretch
/// the diff keeps no line of as the reason another stretch is in the
/// diff, reads a line of a statement the input moved to another
/// module as moved by the input when only its reads of other files are
/// written differently, judges the place of a unit the two trees print
/// on different numbers of lines by the lines both have of it, and
/// knows a stretch that stood while code the input moved passed it.
pub const SCORER_VERSION: u64 = 8;

/// An object from `(key, value)` pairs, in order.
pub fn obj(entries: Vec<(&str, JsValue)>) -> JsValue {
    let mut o = JsObject::new();
    for (k, v) in entries {
        o.insert(k, v);
    }
    JsValue::Object(o)
}

pub fn text(s: &str) -> JsValue {
    JsValue::str(s)
}

pub fn texts<S: AsRef<str>>(items: &[S]) -> JsValue {
    JsValue::str_array(items)
}

/// The value at a dotted path (`churn.layout.real`), if present.
pub fn at<'v>(v: &'v JsValue, path: &str) -> Option<&'v JsValue> {
    path.split('.')
        .try_fold(v, |cur, key| cur.as_object()?.get(key))
}

/// The number at a dotted path, if present and numeric.
pub fn number_at(v: &JsValue, path: &str) -> Option<f64> {
    match at(v, path)? {
        JsValue::Number(n) => Some(*n),
        _ => None,
    }
}

/// Whether a parsed JSON file is a label card (shape, not file name: a
/// run manifest also has a string `pair`).
pub fn is_scorecard(v: &JsValue) -> bool {
    at(v, "pair").and_then(JsValue::as_str).is_some()
        && at(v, "labels").and_then(JsValue::as_object).is_some()
}
