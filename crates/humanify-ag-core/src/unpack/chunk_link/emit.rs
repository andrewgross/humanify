//! Writing the linked program: Bun's single-file CommonJS layout (the
//! `@bun-cjs` pragma and wrapper), the chunks in the written order, each
//! chunk's imports and exports gone and every name its linked one.

use super::analyse::{Chunk, Declarator, Edit, Imported, Spec, Stmt, StmtKind};
use super::error::LinkError;
use super::graph::{Order, Placement, Target, resolve_export, resolve_sym};
use super::modules::Split;
use super::names::Names;
use super::{ChunkSpan, LinkMark, LinkRun, LinkerText};

pub(super) struct Plan<'a> {
    pub chunks: &'a [Chunk],
    pub order: &'a Order,
    pub placement: &'a Placement,
    pub names: &'a Names,
    /// Per chunk, the chunks whose init its init calls (`graph::init_calls`).
    pub init_calls: &'a [Vec<usize>],
    /// Per chunk, its modules when its init is written per module
    /// (`modules::splits`).
    pub split: &'a [Option<Split>],
    /// Per chunk, the edits that replace its embedded-file uses
    /// (`embedded::resolve`).
    pub embedded: &'a [Vec<Edit>],
}

// default: legacy, untriaged: a Result error becomes a value here
#[allow(clippy::disallowed_methods)]
fn key(name: &str) -> String {
    if humanify_ag_model::js::is_loose_identifier(name) {
        name.to_string()
    } else {
        serde_json::to_string(name).unwrap_or_default()
    }
}

/// Linked text being written, with the runs copied unedited from a chunk.
#[derive(Default)]
struct Buf {
    text: String,
    /// `(offset in text, offset in the chunk, length, edited)`.
    runs: Vec<(u32, u32, u32, bool)>,
    /// `(offset in text, length, what the linker wrote there)`.
    marks: Vec<(u32, u32, LinkerText)>,
    /// Where a source module starts, the chunk's first left out.
    module_starts: Vec<u32>,
}

impl Buf {
    /// Linker text of the given kind.
    fn mark(&mut self, s: &str, kind: LinkerText) {
        if !s.is_empty() {
            self.marks
                .push((self.text.len() as u32, s.len() as u32, kind));
        }
        self.text.push_str(s);
    }

    fn lit(&mut self, s: &str) {
        self.text.push_str(s);
    }

    /// Linker text that stands for the chunk bytes at `src`.
    fn lit_at(&mut self, s: &str, src: usize) {
        if !s.is_empty() {
            self.runs
                .push((self.text.len() as u32, src as u32, s.len() as u32, true));
        }
        self.text.push_str(s);
    }

    fn copy(&mut self, text: &str, from: usize, to: usize) {
        if to > from {
            self.runs.push((
                self.text.len() as u32,
                from as u32,
                (to - from) as u32,
                false,
            ));
            self.text.push_str(&text[from..to]);
        }
    }

    /// `text[range]` with the (sorted, disjoint) edits inside it applied.
    fn src(&mut self, text: &str, range: (usize, usize), edits: &[Edit]) {
        let lo = edits.partition_point(|e| e.start < range.0);
        let mut pos = range.0;
        for e in edits[lo..].iter().take_while(|e| e.start < range.1) {
            self.copy(text, pos, e.start);
            self.lit_at(&e.text, e.start);
            pos = e.end;
        }
        self.copy(text, pos, range.1);
    }

    fn append(&mut self, other: Buf) {
        let base = self.text.len() as u32;
        self.runs
            .extend(other.runs.iter().map(|r| (r.0 + base, r.1, r.2, r.3)));
        self.marks
            .extend(other.marks.iter().map(|m| (m.0 + base, m.1, m.2)));
        self.module_starts
            .extend(other.module_starts.iter().map(|s| s + base));
        self.text.push_str(&other.text);
    }
}

/// The linked program and where each part of it came from.
pub(super) struct Linked {
    pub text: String,
    pub runs: Vec<LinkRun>,
    pub spans: Vec<ChunkSpan>,
    pub marks: Vec<LinkMark>,
    pub module_starts: Vec<u32>,
}

/// The program: pragma, wrapper, the entry's header comments, the
/// `__esm` helper when any chunk has an init, every chunk, the wrapper's
/// close.
pub(super) fn program(plan: &Plan<'_>) -> Result<Linked, LinkError> {
    let entry = &plan.chunks[0];
    let first_line = entry.text.lines().next().unwrap_or("");
    let first_stmt = entry
        .stmts
        .first()
        .map_or(entry.text.len(), |s| s.span.start as usize);
    let mut out = format!(
        "{} @bun-cjs\n(function(exports, require, module, __filename, __dirname) {{",
        first_line.trim_end()
    );
    out.push_str(entry.text[first_line.len()..first_stmt].trim_start_matches('\n'));
    if plan.names.of.keys().any(|t| matches!(t, Target::Ns(_))) {
        out.push_str(&format!(
            "var {}=(target,all)=>{{for(var name in all)Object.defineProperty(target,name,{{get:all[name],enumerable:!0,configurable:!0}})}};\n",
            plan.names.export_helper
        ));
    }
    if !plan.names.init.is_empty() {
        out.push_str(&format!(
            "var {}=(fn,res)=>()=>(fn&&(res=fn(fn=0)),res);\n",
            plan.names.esm_helper
        ));
    }
    let (mut runs, mut spans, mut marks) = (Vec::new(), Vec::new(), Vec::new());
    let mut module_starts = Vec::new();
    for &c in &plan.order.chunks {
        let buf = chunk(plan, c)?;
        let base = out.len() as u32;
        runs.extend(buf.runs.iter().map(|r| LinkRun {
            out: r.0 + base,
            chunk: c as u32,
            src: r.1,
            len: r.2,
            edited: r.3,
        }));
        marks.extend(buf.marks.iter().map(|m| LinkMark {
            out: m.0 + base,
            len: m.1,
            chunk: c as u32,
            text: m.2,
        }));
        module_starts.push(base);
        module_starts.extend(buf.module_starts.iter().map(|s| s + base));
        out.push_str(&buf.text);
        spans.push(ChunkSpan {
            out: base,
            end: out.len() as u32,
            chunk: c as u32,
        });
        out.push('\n');
    }
    out.push_str("})\n");
    Ok(Linked {
        text: out,
        runs,
        spans,
        marks,
        module_starts,
    })
}

/// The edits that rename a chunk's bindings to their linked names and
/// replace its lazy loads.
fn edits(plan: &Plan<'_>, c: usize) -> Result<Vec<Edit>, LinkError> {
    let chunk = &plan.chunks[c];
    let removed: Vec<(u32, u32)> = chunk
        .stmts
        .iter()
        .filter(|s| matches!(s.kind, StmtKind::Removed))
        .map(|s| (s.span.start, s.span.end))
        .collect();
    let kept = |start: u32| !removed.iter().any(|r| start >= r.0 && start < r.1);
    let mut out = Vec::new();
    for s in &chunk.syms {
        let target = resolve_sym(plan.chunks, c, s.id)?;
        let new = plan.names.name(target);
        if new == s.name {
            continue;
        }
        let own = target == Target::Sym(c, s.id);
        let sites = own.then_some(&s.decls).into_iter().flatten().chain(&s.refs);
        for site in sites.filter(|site| kept(site.span.start)) {
            let text = if site.shorthand {
                format!("{}: {new}", s.name)
            } else {
                new.to_string()
            };
            out.push(Edit {
                start: site.span.start as usize,
                end: site.span.end as usize,
                text,
            });
        }
    }
    for edge in &chunk.lazy {
        let (start, end) = (edge.span.start as usize, edge.span.end as usize);
        out.retain(|e| e.start < start || e.end > end);
        out.push(Edit {
            start,
            end,
            text: lazy_load(plan, edge.target, edge.sync),
        });
    }
    out.extend(chunk.meta_edits.iter().cloned());
    for e in &plan.embedded[c] {
        // A text read replaces its whole call: the callee's edits go.
        out.retain(|x| x.start < e.start || x.end > e.end);
        out.push(e.clone());
    }
    for &(start, decl) in &chunk.export_prefixes {
        out.push(Edit {
            start: start as usize,
            end: decl as usize,
            text: String::new(),
        });
    }
    out.sort();
    out.dedup();
    let out = drop_require_aliases(plan, c, out);
    if let Some(w) = out.windows(2).find(|w| w[0].end > w[1].start) {
        return Err(LinkError::OverlappingEdits {
            path: chunk.path.clone(),
            at: w[1].start,
        });
    }
    Ok(out)
}

fn is_dropped(plan: &Plan<'_>, c: usize, d: &Declarator) -> bool {
    d.require_alias
        && d.names
            .first()
            .is_some_and(|s| plan.names.require_aliases.contains(&(c, *s)))
}

/// Cuts the dropped `import.meta.require` aliases out of the kept `var`
/// statements that declare them (the whole statement when it declares
/// nothing else), so the other declarators are still copied from their
/// own bytes. Moved statements drop theirs in [`statement`].
fn drop_require_aliases(plan: &Plan<'_>, c: usize, mut edits: Vec<Edit>) -> Vec<Edit> {
    let chunk = &plan.chunks[c];
    for (i, st) in chunk.stmts.iter().enumerate() {
        let StmtKind::Var(ds) = &st.kind else {
            continue;
        };
        if plan.placement.moved[c][i] {
            continue;
        }
        for (start, end) in dropped_ranges(ds, st.span, |d| is_dropped(plan, c, d)) {
            edits.retain(|e| e.end <= start || e.start >= end);
            edits.push(Edit {
                start,
                end,
                text: String::new(),
            });
        }
    }
    edits.sort();
    edits
}

/// The bytes to cut from a `var` statement so that its dropped
/// declarators go: each up to the declarator after it, those behind the
/// last kept one from that one's end.
fn dropped_ranges(
    ds: &[Declarator],
    whole: oxc_span::Span,
    dropped: impl Fn(&Declarator) -> bool,
) -> Vec<(usize, usize)> {
    let end_of = |d: &Declarator| d.init.map_or(d.pattern.end, |s| s.end) as usize;
    let Some(last_kept) = ds.iter().rposition(|d| !dropped(d)) else {
        return vec![(whole.start as usize, whole.end as usize)];
    };
    let mut out: Vec<(usize, usize)> = ds[..=last_kept]
        .windows(2)
        .filter(|w| dropped(&w[0]))
        .map(|w| (w[0].pattern.start as usize, w[1].pattern.start as usize))
        .collect();
    if last_kept + 1 < ds.len() {
        out.push((end_of(&ds[last_kept]), end_of(&ds[ds.len() - 1])));
    }
    out
}

/// `import(<chunk>)` → `Promise.resolve().then(() => (init(), ns))`, what
/// Bun writes for an `import()` inside one file; `import.meta.require(
/// <chunk>)` → `(init(), ns)`.
fn lazy_load(plan: &Plan<'_>, target: usize, sync: bool) -> String {
    let ns = plan.names.name(Target::Ns(target));
    let value = match plan.names.init.get(&target) {
        Some(init) => format!("({init}(), {ns})"),
        None => ns.to_string(),
    };
    if sync {
        value
    } else {
        format!("Promise.resolve().then(() => {value})")
    }
}

/// One chunk: its namespace object and kept statements at the top level,
/// then its init: the inits of the lazy chunks it imports, its external
/// loads, its moved statements (ESM: a module's imports are evaluated
/// before its body).
fn chunk(plan: &Plan<'_>, c: usize) -> Result<Buf, LinkError> {
    let ch = &plan.chunks[c];
    let edits = edits(plan, c)?;
    let mut top = Buf::default();
    let mut init = Buf::default();
    for comment in &ch.leading_comments {
        top.lit(comment);
        top.lit("\n");
    }
    let loads = externals(plan, c);
    let eager = plan.order.eager[c];
    external_loads(&mut top, &loads, |l| eager || l.inert, "var ");
    let names: Vec<&str> = loads
        .iter()
        .filter(|l| !eager && !l.inert && !l.name.is_empty())
        .map(|l| l.name.as_str())
        .collect();
    if !names.is_empty() {
        top.mark(
            &format!("var {};", names.join(",")),
            LinkerText::ExternalNames,
        );
    }
    if let Some(ns) = plan.names.of.get(&Target::Ns(c)) {
        top.mark(&format!("var {ns}={{}};"), LinkerText::Namespace);
        top.mark(&namespace(plan, c, ns)?, LinkerText::Exports);
    }
    if plan.names.init.contains_key(&c) {
        for d in &plan.init_calls[c] {
            if let Some(name) = plan.names.init.get(d) {
                init.mark(
                    &format!("{name}();"),
                    LinkerText::Call { target: *d as u32 },
                );
            }
        }
        external_loads(&mut init, &loads, |l| !eager && !l.inert, "");
    }
    let split = plan.split[c].as_ref();
    let per_module = || -> Vec<Buf> {
        split
            .map(|s| s.modules.keys.iter().map(|_| Buf::default()).collect())
            .unwrap_or_default()
    };
    let mut module_inits = per_module();
    // Each module's top-level code, written just before its own init:
    // the fossil reader takes a module as the statements up to its init.
    let mut module_tops = per_module();
    let mut prev_end = ch.stmts.first().map_or(0, |s| s.span.start as usize);
    for (i, st) in ch.stmts.iter().enumerate() {
        let range = (prev_end, st.span.end as usize);
        prev_end = st.span.end as usize;
        let out = Out {
            text: &ch.text,
            edits: &edits,
            range,
        };
        let at = (c, i);
        let pair = match split {
            Some(s) => {
                let m = s.modules.of[i];
                (&mut module_tops[m], &mut module_inits[m])
            }
            None => (&mut top, &mut init),
        };
        statement(plan, at, st, &out, pair)?;
    }
    if let Some(split) = split {
        // The module inits run in a chain: the first runs what the chunk's
        // init would run first (the inits of the chunks it imports, its
        // external loads), each later one first runs the one before it,
        // and the chunk's loaders run the last.
        let mut before: Option<(&str, u32)> = None;
        for (m, (module_top, module_init)) in module_tops.into_iter().zip(module_inits).enumerate()
        {
            if m > 0 {
                top.module_starts.push(top.text.len() as u32);
            }
            top.append(module_top);
            if !split.with_init.contains(&m) {
                continue;
            }
            let nth = before.map_or(0, |(_, n)| n + 1);
            let name = plan.names.module_init[&(c, m)].as_str();
            let mark = LinkerText::ModuleInit { nth };
            top.mark(
                &format!("var {name}={}(()=>{{", plan.names.esm_helper),
                mark,
            );
            match before {
                None => top.append(std::mem::take(&mut init)),
                Some((prev, n)) => {
                    top.mark(&format!("{prev}();"), LinkerText::ModuleCall { nth: n })
                }
            }
            top.append(module_init);
            top.mark("});", mark);
            before = Some((name, nth));
        }
        return Ok(top);
    }
    if let Some(name) = plan.names.init.get(&c) {
        top.mark(
            &format!("var {name}={}(()=>{{", plan.names.esm_helper),
            LinkerText::Init,
        );
        top.append(init);
        top.mark("});", LinkerText::Init);
    }
    Ok(top)
}

struct Out<'a> {
    text: &'a str,
    edits: &'a [Edit],
    /// The statement with the whitespace and comments before it.
    range: (usize, usize),
}

impl Out<'_> {
    fn all(&self, buf: &mut Buf) {
        buf.src(self.text, self.range, self.edits);
    }

    fn span(&self, buf: &mut Buf, s: oxc_span::Span) {
        buf.src(self.text, (s.start as usize, s.end as usize), self.edits);
    }
}

fn statement(
    plan: &Plan<'_>,
    (c, i): (usize, usize),
    st: &Stmt,
    out: &Out<'_>,
    (top, init): (&mut Buf, &mut Buf),
) -> Result<(), LinkError> {
    let moved = plan.placement.moved[c][i];
    let name = |s| plan.names.name(Target::Sym(c, s)).to_string();
    match &st.kind {
        StmtKind::Removed => {}
        StmtKind::DefaultExpr { expr, .. } => {
            let d = plan.names.name(Target::Default(c));
            let value = if moved {
                top.mark(&format!("var {d};"), LinkerText::Decl { src: expr.start });
                init.lit_at(&format!("{d}="), expr.start as usize);
                init
            } else {
                top.lit_at(&format!("var {d}="), expr.start as usize);
                top
            };
            out.span(value, *expr);
            value.lit(";");
        }
        _ if !moved => out.all(top),
        StmtKind::Var(ds) => {
            let stays = &plan.placement.stays[c][i];
            let (kept, moved): (Vec<_>, Vec<_>) = ds
                .iter()
                .zip(stays)
                .filter(|(d, _)| !is_dropped(plan, c, d))
                .partition(|(_, s)| **s);
            let names: Vec<String> = moved
                .iter()
                .flat_map(|(d, _)| d.names.iter())
                .map(|s| name(*s))
                .collect();
            if !names.is_empty() {
                top.mark(
                    &format!("var {};", names.join(",")),
                    LinkerText::Decl { src: st.span.start },
                );
            }
            for (k, (d, _)) in kept.iter().enumerate() {
                top.lit_at(if k == 0 { "var " } else { "," }, d.pattern.start as usize);
                declarator(d, out, top);
            }
            if !kept.is_empty() {
                top.lit(";");
            }
            let assigned: Vec<_> = moved.iter().filter(|(d, _)| d.init.is_some()).collect();
            for (k, (d, _)) in assigned.iter().enumerate() {
                if k > 0 {
                    init.lit(",");
                }
                assignment(d, out, init);
            }
            if !assigned.is_empty() {
                init.lit(";");
            }
        }
        StmtKind::Class { name: sym, .. } => {
            let n = name(*sym);
            top.mark(
                &format!("var {n};"),
                LinkerText::Decl { src: st.span.start },
            );
            init.lit_at(&format!("{n}="), st.span.start as usize);
            out.span(init, st.span);
            init.lit(";");
        }
        _ => out.all(init),
    }
    Ok(())
}

/// A declarator as written (with its edits).
fn declarator(d: &Declarator, out: &Out<'_>, buf: &mut Buf) {
    let end = d.init.map_or(d.pattern.end, |s| s.end);
    out.span(buf, oxc_span::Span::new(d.pattern.start, end));
}

/// A moved declarator as an assignment to its hoisted names.
fn assignment(d: &Declarator, out: &Out<'_>, buf: &mut Buf) {
    let Some(value) = d.init else {
        return;
    };
    if !d.simple {
        buf.lit_at("(", d.pattern.start as usize);
    }
    out.span(buf, d.pattern);
    buf.lit("=");
    out.span(buf, value);
    if !d.simple {
        buf.lit(")");
    }
}

/// One import of something that is not a chunk.
struct Load {
    /// The binding; empty for a side-effect import.
    name: String,
    /// The expression that loads it.
    value: String,
    /// Loading it runs no code of the program.
    inert: bool,
}

/// A chunk's imports of anything that is not a chunk, as `require`s (what
/// Bun's CommonJS output does with a Node built-in). An eager chunk
/// declares them at its top. A lazy one declares the inert ones at its top
/// and loads the rest in its init.
// default: legacy, untriaged: a Result error becomes a value here
#[allow(clippy::disallowed_methods)]
fn externals(plan: &Plan<'_>, c: usize) -> Vec<Load> {
    let mut loads = Vec::new();
    let mut load = |name: &str, value: String, inert: bool| {
        loads.push(Load {
            name: name.to_string(),
            value,
            inert,
        });
    };
    if let Some(init) = to_esm_init(plan, c) {
        load("", format!("{init}()"), false);
    }
    for (k, d) in plan.chunks[c].imports.iter().enumerate() {
        let Spec::External(spec) = &d.spec else {
            continue;
        };
        let q = serde_json::to_string(spec).unwrap_or_default();
        let built_in = !d.loads_in_init();
        let Some(ext) = plan.names.external.get(&(c, k)) else {
            load("", format!("require({q})"), false);
            continue;
        };
        if let Some(d) = &ext.default {
            match &ext.to_esm {
                Some(h) => load(d, format!("{h}(require({q}))"), false),
                None => load(d, format!("{{default:require({q})}}"), false),
            }
        }
        if let Some(ns) = &ext.ns {
            load(ns, format!("require({q})"), built_in);
        }
    }
    loads
}

/// The init a chunk must run before its external loads call `__toESM`:
/// the helper's chunk's, when that chunk is lazy and not one this chunk
/// imports (whose inits run first anyway). ESM never calls the helper
/// here — the linker does, so the linker orders it.
fn to_esm_init<'p>(plan: &'p Plan<'_>, c: usize) -> Option<&'p str> {
    let uses = plan.chunks[c].imports.iter().enumerate().any(|(k, _)| {
        plan.names
            .external
            .get(&(c, k))
            .is_some_and(|e| e.to_esm.is_some())
    });
    let h = plan.names.to_esm_chunk?;
    if !uses || plan.order.eager[h] || plan.chunks[c].static_deps.contains(&h) {
        return None;
    }
    plan.names.init.get(&h).map(String::as_str)
}

/// The external loads `wanted` picks: declarations (`declare` is `var `)
/// or the first statements of a lazy chunk's init.
fn external_loads(buf: &mut Buf, loads: &[Load], wanted: impl Fn(&Load) -> bool, declare: &str) {
    for (nth, l) in loads.iter().enumerate().filter(|(_, l)| wanted(l)) {
        let text = if l.name.is_empty() {
            format!("{};", l.value)
        } else {
            format!("{declare}{}={};", l.name, l.value)
        };
        buf.mark(&text, LinkerText::Load { nth: nth as u32 });
    }
}

/// The call that fills a chunk's namespace object (`var ns={}`), Bun's
/// way: `__export(ns,{name:()=>binding,…})` — a live getter per export.
fn namespace(plan: &Plan<'_>, c: usize, ns: &str) -> Result<String, LinkError> {
    let mut props = Vec::new();
    for (name, _) in &plan.chunks[c].exports {
        let t = resolve_export(plan.chunks, c, &Imported::Name(name.clone()))?;
        props.push(format!("{}:()=>{}", key(name), plan.names.name(t)));
    }
    Ok(format!(
        "{}({ns},{{{}}});",
        plan.names.export_helper,
        props.join(",")
    ))
}
