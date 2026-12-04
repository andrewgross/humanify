//! The prompt builders — src/llm/prompts.ts — and the provider's render
//! selection (openai-compatible.ts `buildBatchUserPrompt`, mirrored by the
//! dump's `renderRequestUserPrompt`).
//!
//! The rendered prompts ARE the disk cache's key (exp233,
//! `humanify_ag_model::llm::cache_key_of`): a byte that changes here
//! re-keys the request, and a request field that never reaches the text
//! (most of `usedNames`: the prompt shows the first 50 in SET ORDER) never
//! moves the key. The TS-side prompt gate and probe vectors were retired
//! with the other parity fixtures (2026-09-28): the builders are pinned by
//! their unit tests and, end to end, by the e2e and eval runs.
//!
//! JS semantics reproduced, each one a TS expression:
//! - `used_names` is a Set in insertion order; the prompt shows
//!   `[...usedNames].slice(0, 50)` (200, eligibility-filtered, for
//!   module-level prompts);
//! - truthiness: an EMPTY `priorVersionCode`, `userPrompt`,
//!   `systemPrompt`, hint or suggested name is absent;
//! - `Object.entries(alreadyRenamed)` enumerates index-like keys first —
//!   [`StrMap`] is already in JS enumeration order (built through
//!   `JsRecord`);
//! - `record[key]` falls through to `Object.prototype` ([`js_record`]).

use humanify_ag_model::llm::{BatchRenameRequest, PriorRejects, RenameFailures, StrMap};

use super::js_record;
use crate::rename::floor::is_minified_echo;
use crate::rename::name_profile::NameProfile;
use crate::rename::validated::NameHolder;
use crate::rename::validated::scopes::BindingKind;

/// System prompt for batch renaming all identifiers in a function at once.
pub const BATCH_RENAME_SYSTEM_PROMPT: &str = "You are an expert JavaScript developer helping to deobfuscate minified code.

Your task is to analyze a minified function and suggest meaningful, descriptive names for ALL identifiers at once.

CRITICAL RULES:
- You MUST provide a mapping for EVERY identifier listed. Do not skip any.
- All suggested names MUST be unique — no two identifiers can map to the same name.
- Respond with ONLY a JSON object. No explanation, no markdown, just the JSON.

Naming Guidelines:
- First understand what the function DOES semantically
- Name the function based on its PURPOSE (e.g., \"splitStringIntoChunks\" not \"processData\")
- Name variables based on what they REPRESENT (e.g., \"chunkSize\" not \"tVal\")
- Use camelCase for variables and functions
- Use PascalCase for classes/constructors (look for 'this' usage, 'new' calls)
- Start function names with verbs (get, set, fetch, create, handle, process, etc.)
- Name loop counters meaningfully when possible (index, i, j are OK for simple loops)
- Never shadow global built-in names (Date, Math, JSON, Array, Object, Map, Set, Promise, Error, Buffer, console, process, etc.) — this breaks the program at runtime";

/// System prompt for module-level identifier renaming.
pub const MODULE_LEVEL_RENAME_SYSTEM_PROMPT: &str = "You are an expert JavaScript developer helping to deobfuscate minified code.

Your task is to analyze top-level module declarations and suggest meaningful, descriptive names for minified identifiers.

Guidelines:
- For imports: use context from the module path (e.g., import { webcrypto as a } → webcrypto is already a good hint)
- For constants: use UPPER_SNAKE_CASE if the value is a true constant (literal number/string), camelCase otherwise
- For variables (let): use camelCase based on how they're used
- Be specific but concise
- Every identifier in the list MUST have a mapping
- All suggested names MUST be unique (no duplicates)
- Never use reserved words (if, for, class, etc.) or global built-in names (Date, Math, JSON, Array, Object, Map, Set, Promise, Error, Buffer, console, process, etc.) — shadowing these breaks the program

Respond with ONLY a JSON object mapping each original name to a descriptive name.";

/// The system prompt of the ask about class-private members: the
/// module-level ask's, worded for members.
pub const PRIVATE_MEMBER_RENAME_SYSTEM_PROMPT: &str = "You are an expert JavaScript developer helping to deobfuscate minified code.

Your task is to analyze the class-private members of one class and suggest meaningful, descriptive names for the minified ones.

Guidelines:
- Name a field for what it holds and a method for what it does, in camelCase
- Keep the leading # of every name
- Be specific but concise
- Every identifier in the list MUST have a mapping
- All suggested names MUST be unique (no duplicates)
- Never use reserved words (if, for, class, etc.) or the name constructor

Respond with ONLY a JSON object mapping each original name to a descriptive name.";

/// Cap on the used-names list a function prompt shows.
const USED_NAMES_CAP: usize = 50;
/// Cap on per-identifier prior-name hints rendered in a rename prompt.
const MAX_PRIOR_NAME_HINTS: usize = 40;
/// Cap on the used-names list carried by module-level rename prompts.
const MODULE_USED_NAMES_CAP: usize = 200;

/// A `Record<string, string[]>` (module-level assignment / usage context),
/// in JS enumeration order. Read by key only.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ArrayRecord(pub Vec<(String, Vec<String>)>);

impl ArrayRecord {
    /// `record[key]` for an own key. An inherited `Object.prototype`
    /// member reads as absent here: the TS reads its `.length` (0 for
    /// `toString`/`valueOf`/`toLocaleString`, so skipped — the same as
    /// absent) or CRASHES iterating a function of length ≥ 1
    /// (`hasOwnProperty`, `constructor`, …) — a crash the port does not
    /// reproduce (unreachable on the oracle pairs; no identifier is a
    /// prototype name).
    fn get(&self, key: &str) -> Option<&[String]> {
        self.0
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_slice())
    }
}

impl<'de> serde::Deserialize<'de> for ArrayRecord {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        humanify_ag_model::llm::JsRecord::<Vec<String>>::deserialize(deserializer)
            .map(|r| ArrayRecord(r.0))
    }
}

/// What a module-level ask is about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AskSubject {
    /// Top-level bindings of a module.
    #[default]
    ModuleBindings,
    /// Class-private members (`#name`) of one class.
    PrivateMembers,
}

impl AskSubject {
    fn lead(self) -> &'static str {
        match self {
            AskSubject::ModuleBindings => {
                "Analyze these top-level module identifiers and suggest descriptive names.\n\n"
            }
            AskSubject::PrivateMembers => {
                "Analyze these class-private members of one class and suggest descriptive names. Keep the leading # of each name.\n\n"
            }
        }
    }

    /// The system prompt of an ask about this subject.
    pub fn system_prompt(self) -> &'static str {
        match self {
            AskSubject::ModuleBindings => MODULE_LEVEL_RENAME_SYSTEM_PROMPT,
            AskSubject::PrivateMembers => PRIVATE_MEMBER_RENAME_SYSTEM_PROMPT,
        }
    }
}

/// The module-level builders' inputs (`buildModuleLevelRenameBody`'s
/// arguments bar the eligibility predicate).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModuleLevelInput {
    pub subject: AskSubject,
    /// Each asked identifier's OWN declaration (2026-10-04: a substring
    /// search over the batch's declarations could show a neighbour's
    /// declaration that merely mentions the id).
    pub declarations: StrMap,
    pub assignment_context: ArrayRecord,
    pub usage_examples: ArrayRecord,
    pub identifiers: Vec<String>,
    /// A Set in insertion order.
    pub used_names: Vec<String>,
    pub suggested_names: Option<StrMap>,
}

/// The function retry builders' inputs (`buildBatchRenameRetryBody`).
#[derive(Clone, Copy, Debug)]
pub struct RetryInput<'a> {
    pub code: &'a str,
    pub identifiers: &'a [String],
    /// A Set in insertion order.
    pub used_names: &'a [String],
    pub previous_attempt: &'a StrMap,
    pub failures: &'a RenameFailures,
    /// The ACCUMULATED rejected suggestions per id (a barrier/sweep
    /// re-ask's disclosure — every prior suggestion, each with its
    /// reason); None on a lane round-2, which knows one suggestion per id
    /// and reads it off `previous_attempt`.
    pub prior_rejects: Option<&'a PriorRejects>,
    pub prior_version_code: Option<&'a str>,
    pub already_renamed: Option<&'a StrMap>,
    /// The run's minifier name profile: an identifier returned as itself
    /// is told it IS the minified name only when it is a minifier token
    /// under it (`rename::floor::is_minified_echo`).
    pub name_profile: NameProfile,
}

fn non_empty(s: Option<&str>) -> Option<&str> {
    s.filter(|s| !s.is_empty())
}

fn first_n(names: &[String], n: usize) -> String {
    names
        .iter()
        .take(n)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ")
}

/// `{ "a": "descriptiveName", "b": "descriptiveName" }`
fn mapping_template(identifiers: &[String]) -> String {
    let items: Vec<String> = identifiers
        .iter()
        .map(|id| format!("\"{id}\": \"descriptiveName\""))
        .collect();
    format!("{{ {} }}", items.join(", "))
}

/// Builds the user prompt for batch renaming (`buildBatchRenamePrompt`).
pub fn build_batch_rename_prompt(r: &BatchRenameRequest) -> String {
    let ids = &r.identifiers;
    let mut p = String::from(
        "Analyze this function and suggest descriptive names for ALL listed identifiers:\n\n",
    );
    p += &format!("```javascript\n{}\n```\n\n", r.code);
    p += &format!("Identifiers to rename: {}\n\n", ids.join(", "));
    if let Some(vars) = r.context_vars.as_ref().filter(|v| !v.is_empty()) {
        p += "Surrounding scope variables (for context only, do NOT rename these):\n";
        for v in vars {
            p += &format!("  {v}\n");
        }
        p += "\n";
    }
    if !r.callee_signatures.is_empty() {
        p += "This function calls:\n";
        for c in &r.callee_signatures {
            p += &format!("- {}({})\n", c.name, c.params.join(", "));
        }
        p += "\n";
    }
    if !r.callsites.is_empty() {
        p += "This function is called as:\n";
        for site in r.callsites.iter().take(3) {
            p += &format!("- {site}\n");
        }
        p += "\n";
    }
    p += &render_prior_version_block(
        r.prior_version_code.as_deref(),
        r.prior_version_names.as_deref(),
        r.prior_name_hints.as_ref(),
    );
    p += &render_prior_name_hints(ids, r.prior_name_hints.as_ref());
    p += &render_already_renamed(r.already_renamed.as_ref());
    if !r.used_names.is_empty() {
        p += &format!(
            "Names already in use (MUST avoid these): {}\n\n",
            first_n(&r.used_names, USED_NAMES_CAP)
        );
    }
    p += &format!(
        "You MUST respond with a JSON object containing exactly {} mappings — one for each identifier listed above:\n",
        ids.len()
    );
    p + &mapping_template(ids)
}

/// The prior-version reuse block, or "" without prior code. The flat name
/// bag omits every name some per-id hint already carries
/// (`Object.values(priorNameHints)` — own values only).
fn render_prior_version_block(
    code: Option<&str>,
    names: Option<&[String]>,
    hints: Option<&StrMap>,
) -> String {
    let Some(code) = non_empty(code) else {
        return String::new();
    };
    let mut s = String::from("IMPORTANT — A prior version of this function was already named:\n\n");
    s += &format!("```javascript\n{code}\n```\n\n");
    s += "You MUST reuse the names from the prior version unless the function's behavior has changed enough that a name is no longer accurate. ";
    s += "Small structural changes (reordered conditions, added error handling, extra parameters) do NOT justify renaming — keep the prior names. ";
    s += "Only choose a different name when the identifier's purpose has fundamentally changed. ";
    s += "If a prior name conflicts with an already-used name listed below, choose a close variant (e.g., \"handleError\" → \"handleComponentError\") rather than an unrelated name.\n\n";
    let hinted = |n: &str| hints.is_some_and(|h| h.0.iter().any(|(_, v)| v == n));
    let flat: Vec<&str> = names
        .unwrap_or_default()
        .iter()
        .map(String::as_str)
        .filter(|n| !hinted(n))
        .collect();
    if !flat.is_empty() {
        s += &format!(
            "Reuse these names from the prior version for unchanged logic: {}\n\n",
            flat.join(", ")
        );
    }
    s
}

/// The per-identifier prior-name hint block, or "" when empty: each
/// requested identifier whose hint is truthy and differs from it, first 40.
fn render_prior_name_hints(identifiers: &[String], hints: Option<&StrMap>) -> String {
    let Some(hints) = hints else {
        return String::new();
    };
    let mut pairs = Vec::new();
    for id in identifiers {
        if let Some(prior) = js_record::get_truthy(hints, id).filter(|p| p != id) {
            pairs.push((id, prior));
        }
        if pairs.len() >= MAX_PRIOR_NAME_HINTS {
            break;
        }
    }
    if pairs.is_empty() {
        return String::new();
    }
    let mut s = String::from(
        "These identifiers were named as follows in the prior version. Reuse the exact name unless the identifier's role changed:\n",
    );
    for (id, prior) in pairs {
        s += &format!("  {id} → {prior}\n");
    }
    s + "\n"
}

/// The already-renamed section, or "" when absent or empty.
fn render_already_renamed(already: Option<&StrMap>) -> String {
    let Some(map) = already.filter(|m| !m.0.is_empty()) else {
        return String::new();
    };
    let mut s = String::from(
        "These identifiers in the same scope were already renamed (do NOT rename them again, keep your suggestions consistent with them):\n",
    );
    for (old, new) in &map.0 {
        s += &format!("  {old} → {new}\n");
    }
    s + "\n"
}

/// Shared response-format tail for retry prompts
/// (`buildRenameResponseInstruction`).
pub fn build_rename_response_instruction(identifiers: &[String]) -> String {
    format!(
        "Respond with JSON mapping each identifier to a UNIQUE name:\n{}",
        mapping_template(identifiers)
    )
}

/// The rejected-name block both retry renderers share: every suggestion
/// that failed, deduplicated in first-seen order (a Set). With the
/// accumulated [`PriorRejects`] (a barrier/sweep re-ask) EVERY prior
/// suggestion of each failed id is blocklisted, oldest first; without
/// them (a lane round-2) the one suggestion `previous_attempt` carries.
fn render_rejected_names(
    prev: &StrMap,
    f: &RenameFailures,
    prior: Option<&PriorRejects>,
) -> String {
    let mut rejected: Vec<String> = Vec::new();
    let mut push = |s: &str| {
        if !rejected.iter().any(|r| r == s) {
            rejected.push(s.to_string());
        }
    };
    for name in f.duplicates.iter().chain(&f.unchanged).chain(&f.invalid) {
        match prior.and_then(|p| p.get(name)).filter(|l| !l.is_empty()) {
            Some(list) => {
                for r in list {
                    push(&r.name);
                }
            }
            None => {
                if let Some(s) = js_record::get_truthy(prev, name) {
                    push(&s);
                }
            }
        }
    }
    if rejected.is_empty() {
        return String::new();
    }
    format!("\nDO NOT suggest these names: {}\n", rejected.join(", "))
}

/// The missing ids, and — when the previous answer used keys that belong
/// to no asked identifier (`naming::answer_keys`, finding #85) — those
/// keys, with the instruction to key by the listed identifiers exactly.
/// Without stray keys the line is byte-for-byte what it always was.
fn missing_line(f: &RenameFailures) -> String {
    if f.missing.is_empty() {
        return String::new();
    }
    let mut s = format!(
        "- These identifiers were MISSING from your response: {}\n",
        f.missing.join(", ")
    );
    if !f.stray_keys.is_empty() {
        let keys: Vec<String> = f.stray_keys.iter().map(|k| format!("\"{k}\"")).collect();
        s += &format!(
            "- Your response used keys that are not listed identifiers: {}. Use EXACTLY the listed identifiers, character for character, as the JSON keys.\n",
            keys.join(", ")
        );
    }
    s
}

/// One disclosure line for a rejected suggestion (the two renderers'
/// shared wording — a barrier/sweep re-ask reuses it per ACCUMULATED
/// entry, a lane round-2 once per id from `previous_attempt`).
fn failure_line(
    name: &str,
    sug: &str,
    invalid: bool,
    borrowed: Option<&str>,
    held_by: Option<&str>,
    profile: NameProfile,
) -> String {
    if sug == name {
        // An echo refusal (`rename::floor::is_minified_echo`, round 2,
        // 2026-10-03): the "suggestion" IS the minified name.
        echo_line(name, profile)
    } else if let Some(stem) = borrowed {
        format!(
            "- \"{name}\" was suggested as \"{sug}\" which reuses the minified name \"{stem}\" from elsewhere in the code; suggest a descriptive name\n"
        )
    } else if invalid {
        format!(
            "- \"{name}\" was suggested as \"{sug}\" which is not allowed (reserved word, global built-in, or invalid syntax)\n"
        )
    } else if let Some(holder) = held_by {
        // WHO holds the name, when the barrier knew (2026-10-04): a nested
        // parameter tells the model the name would shadow it.
        format!(
            "- \"{name}\" was suggested as \"{sug}\" but that name is already used by {holder}\n"
        )
    } else {
        format!(
            "- \"{name}\" was suggested as \"{sug}\" but that conflicts with an existing name\n"
        )
    }
}

/// How a collision re-ask names WHO holds the rejected name (the
/// `held_by` of a disclosed [`humanify_ag_model::llm::PriorReject`],
/// 2026-10-04): "another variable in the same scope", "a variable in an
/// enclosing scope", "an inner function's parameter", "a global name".
pub fn holder_phrase(holder: NameHolder) -> String {
    let word = |k: BindingKind| match k {
        BindingKind::Param => "parameter",
        BindingKind::Var | BindingKind::Let | BindingKind::Const => "variable",
        BindingKind::Hoisted => "function",
        BindingKind::Module => "import",
        BindingKind::Local => "local name",
        BindingKind::Private => "private member",
    };
    match holder {
        NameHolder::SameScope(k) => format!("another {} in the same scope", word(k)),
        NameHolder::Enclosing(k) => format!("a {} in an enclosing scope", word(k)),
        NameHolder::Inner(BindingKind::Param) => "an inner function's parameter".to_string(),
        NameHolder::Inner(k) => format!("a {} in an inner scope", word(k)),
        NameHolder::Global => "a global name".to_string(),
    }
}

/// The line for an identifier the model returned as ITSELF: a
/// multi-letter minified name is told it IS the minified name (round 2,
/// 2026-10-03 — the echo refusal, `rename::floor::is_minified_echo`); any
/// other name keeps the generic wording.
fn echo_line(name: &str, profile: NameProfile) -> String {
    if is_minified_echo(profile, name, name) {
        format!("- \"{name}\" is the minified name; suggest a descriptive name\n")
    } else {
        format!("- \"{name}\" was returned as itself — you MUST suggest a DIFFERENT name\n")
    }
}

/// Failure diagnostics + rejected-name blocklist for function retries.
/// With the accumulated [`PriorRejects`] every prior suggestion of a
/// duplicate id gets its OWN line (the disclosure the re-ask budget
/// carries across rounds, 2026-09-29); without them the lane round-2's
/// single-suggestion shape renders as before.
fn render_retry_diagnostics(
    prev: &StrMap,
    f: &RenameFailures,
    prior: Option<&PriorRejects>,
    profile: NameProfile,
) -> String {
    let mut s = String::from("Your previous rename suggestions had issues:\n");
    for name in &f.duplicates {
        match prior.and_then(|p| p.get(name)).filter(|l| !l.is_empty()) {
            Some(list) => {
                for r in list {
                    s += &failure_line(
                        name,
                        &r.name,
                        r.invalid,
                        r.borrowed.as_deref(),
                        r.held_by.as_deref(),
                        profile,
                    );
                }
            }
            None => {
                s += &match js_record::get_truthy(prev, name) {
                    Some(sug) => failure_line(name, &sug, false, None, None, profile),
                    None => format!("- \"{name}\" had a duplicate/conflicting name\n"),
                };
            }
        }
    }
    for name in &f.unchanged {
        s += &echo_line(name, profile);
    }
    for name in &f.invalid {
        s += &match js_record::get_truthy(prev, name) {
            Some(sug) => failure_line(name, &sug, true, None, None, profile),
            None => format!("- \"{name}\" had an invalid suggested name\n"),
        };
    }
    s += &missing_line(f);
    s + &render_rejected_names(prev, f, prior)
}

/// The retry prompt without its response-format tail
/// (`buildBatchRenameRetryBody`) — the request's `promptBody`, which is
/// cache-key material.
pub fn build_batch_rename_retry_body(i: &RetryInput<'_>) -> String {
    let mut p = render_retry_diagnostics(
        i.previous_attempt,
        i.failures,
        i.prior_rejects,
        i.name_profile,
    );
    p += &format!("\n{}", render_already_renamed(i.already_renamed));
    p += "\nPlease suggest DIFFERENT names for these remaining identifiers:\n\n";
    p += &format!("```javascript\n{}\n```\n\n", i.code);
    p += &format!(
        "Identifiers still needing names: {}\n\n",
        i.identifiers.join(", ")
    );
    if let Some(prior) = non_empty(i.prior_version_code) {
        p += "IMPORTANT — The prior version of this function used these names:\n\n";
        p += &format!("```javascript\n{prior}\n```\n\n");
        p += "You MUST reuse names from the prior version where the identifier's purpose is the same. Only pick a different name if it conflicts with the used-names list below or the identifier's purpose has fundamentally changed.\n\n";
    }
    p + &format!(
        "Names already in use (MUST avoid ALL of these): {}\n",
        first_n(i.used_names, USED_NAMES_CAP)
    )
}

/// The retry prompt (`buildBatchRenameRetryPrompt`).
pub fn build_batch_rename_retry_prompt(i: &RetryInput<'_>) -> String {
    format!(
        "{}\n{}",
        build_batch_rename_retry_body(i),
        build_rename_response_instruction(i.identifiers)
    )
}

fn indented_block(s: &mut String, title: &str, items: &[String]) {
    if items.is_empty() {
        return;
    }
    *s += title;
    for item in items {
        let lines: Vec<String> = item.split('\n').map(|l| format!("    {l}")).collect();
        *s += &format!("{}\n", lines.join("\n"));
    }
}

fn identifier_profile(input: &ModuleLevelInput, id: &str) -> String {
    let mut s = format!("Identifier: {id}\n");
    let suggested = input
        .suggested_names
        .as_ref()
        .and_then(|m| js_record::get_truthy(m, id));
    if let Some(name) = suggested {
        s += &format!("  Prior version name: {name}\n");
    }
    if let Some(decl) = js_record::get_truthy(&input.declarations, id) {
        s += &format!("  Declaration: {decl}\n");
    }
    indented_block(
        &mut s,
        "  Assignments:\n",
        input.assignment_context.get(id).unwrap_or_default(),
    );
    indented_block(
        &mut s,
        "  Usage:\n",
        input.usage_examples.get(id).unwrap_or_default(),
    );
    s
}

/// The CODE a module-level prompt shows for `id` — its profile's
/// Declaration, Assignments and Usage texts, exactly as
/// [`identifier_profile`] picks them (the prompt guard's input,
/// `naming::shown`; the header and prior-name lines are not code).
pub fn module_shown_text(input: &ModuleLevelInput, id: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    parts.extend(js_record::get_truthy(&input.declarations, id).map(|d| d.into_owned()));
    for record in [&input.assignment_context, &input.usage_examples] {
        parts.extend(record.get(id).unwrap_or_default().iter().cloned());
    }
    parts.join("\n")
}

/// The module-level prompt without its response-format tail
/// (`buildModuleLevelRenameBody`). The used-names line lists only the
/// NON-droppable names, first 200: `is_droppable` is the caller's
/// eligibility predicate COMBINED with the taken-name test (a name this
/// run already applied is never droppable — the collision fix,
/// 2026-09-28), so an ask's avoid-list carries the names actually in use.
pub fn build_module_level_rename_body(
    input: &ModuleLevelInput,
    is_droppable: impl Fn(&str) -> bool,
) -> String {
    let mut p = String::from(input.subject.lead());
    if input
        .suggested_names
        .as_ref()
        .is_some_and(|m| !m.0.is_empty())
    {
        p += "Where a \"Prior version name\" is shown, strongly prefer that name unless the binding's purpose has fundamentally changed in this version.\n\n";
    }
    for id in &input.identifiers {
        p += &identifier_profile(input, id);
        p += "\n";
    }
    p += &format!(
        "Identifiers to rename: {}\n\n",
        input.identifiers.join(", ")
    );
    let used: Vec<&str> = input
        .used_names
        .iter()
        .map(String::as_str)
        .filter(|n| !is_droppable(n))
        .take(MODULE_USED_NAMES_CAP)
        .collect();
    if !used.is_empty() {
        p += &format!(
            "Names already in use (MUST avoid these): {}\n\n",
            used.join(", ")
        );
    }
    p
}

/// The module-level prompt (`buildModuleLevelRenamePrompt`). See
/// [`build_module_level_rename_body`] for the `is_droppable` predicate.
pub fn build_module_level_rename_prompt(
    input: &ModuleLevelInput,
    is_droppable: impl Fn(&str) -> bool,
) -> String {
    format!(
        "{}Respond with JSON mapping EVERY identifier to a new name:\n{}",
        build_module_level_rename_body(input, is_droppable),
        mapping_template(&input.identifiers)
    )
}

/// The retry prefix prepended to a module-level prompt
/// (`buildModuleLevelRetryPrefix`). Unlike the function retry, a
/// duplicate/invalid name without a truthy suggestion gets NO line. With
/// the accumulated [`PriorRejects`] (a barrier re-ask) every prior
/// suggestion of a duplicate id gets its own line, oldest first — the
/// disclosure the re-ask budget carries across rounds (2026-09-29).
pub fn build_module_level_retry_prefix(
    prev: &StrMap,
    f: &RenameFailures,
    prior: Option<&PriorRejects>,
    profile: NameProfile,
) -> String {
    let mut s = String::from("Your previous rename suggestions had issues:\n");
    for name in &f.duplicates {
        match prior.and_then(|p| p.get(name)).filter(|l| !l.is_empty()) {
            Some(list) => {
                for r in list {
                    s += &failure_line(
                        name,
                        &r.name,
                        r.invalid,
                        r.borrowed.as_deref(),
                        r.held_by.as_deref(),
                        profile,
                    );
                }
            }
            None => {
                if let Some(sug) = js_record::get_truthy(prev, name) {
                    s += &failure_line(name, &sug, false, None, None, profile);
                }
            }
        }
    }
    for name in &f.unchanged {
        s += &echo_line(name, profile);
    }
    for name in &f.invalid {
        if let Some(sug) = js_record::get_truthy(prev, name) {
            s += &failure_line(name, &sug, true, None, None, profile);
        }
    }
    s += &missing_line(f);
    s += &render_rejected_names(prev, f, prior);
    s + "\nPlease suggest DIFFERENT names for the remaining identifiers below:\n"
}

/// The user prompt the provider sends for `r`: a truthy `userPrompt`
/// verbatim, else the retry prompt when `isRetry && failures`
/// (`previousAttempt || {}`), else the first-round prompt. The retry
/// prompt discloses the request's ACCUMULATED `priorRejects` when a
/// barrier/sweep re-ask set them.
pub fn render_user_prompt(r: &BatchRenameRequest, profile: NameProfile) -> String {
    if let Some(user) = non_empty(r.user_prompt.as_deref()) {
        return user.to_string();
    }
    if let (Some(true), Some(failures)) = (r.is_retry, r.failures.as_ref()) {
        let empty = StrMap::default();
        return build_batch_rename_retry_prompt(&RetryInput {
            code: &r.code,
            identifiers: &r.identifiers,
            used_names: &r.used_names,
            previous_attempt: r.previous_attempt.as_ref().unwrap_or(&empty),
            failures,
            prior_rejects: r.prior_rejects.as_ref(),
            prior_version_code: r.prior_version_code.as_deref(),
            already_renamed: r.already_renamed.as_ref(),
            name_profile: profile,
        });
    }
    build_batch_rename_prompt(r)
}

/// The system prompt the provider sends: a truthy override, else the
/// batch default.
pub fn render_system_prompt(r: &BatchRenameRequest) -> String {
    non_empty(r.system_prompt.as_deref())
        .unwrap_or(BATCH_RENAME_SYSTEM_PROMPT)
        .to_string()
}

#[cfg(test)]
mod prompts_test;
