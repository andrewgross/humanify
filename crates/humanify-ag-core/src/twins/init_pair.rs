//! Is this lazy-init wrapper the init of that prior module?
//!
//! One answer, asked twice. The naming stage asks before it lets a wrapper
//! carry a prior init name ([`crate::naming::module_names::init_identity`]),
//! and the split asks before it files a module where an init of that name
//! was (`place::assign::fossil`). An init's own text says little: a setup
//! body is a few init calls and assignments with every name masked, and
//! many modules share one shape (`() => {}`, `x = new Map()`). So the
//! answer reads the module:
//!
//! 1. the code the init runs, start-up calls left out, stands once in
//!    this bundle and once in the prior: it is the prior's init;
//! 2. the module and the prior module share at least half their statement
//!    hashes ([`same_module`]);
//! 3. another statement of the module is, by its own hash (once here, in
//!    one prior file), a statement of the prior module's file: upstream
//!    regrouped the module and its code was there.
//!
//! Each caller reads the three facts from its own records; the rule and
//! its threshold are here.

#[cfg(test)]
mod init_pair_test;

/// The lowest multiset Jaccard of two modules' statement hashes at which
/// they are the same module.
pub const SAME_MODULE_FLOOR: f64 = 0.5;

/// Do two modules share at least half their statement hashes (multiset
/// Jaccard over the two SORTED hash lists)?
pub fn same_module(fresh: &[String], prior: &[String]) -> bool {
    crate::similarity::sorted_jaccard(fresh, prior) >= SAME_MODULE_FLOOR
}

/// What says an init is a prior module's init, strongest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum InitEvidence {
    /// The code the init runs, once on both sides.
    UniqueHash,
    /// The two modules share at least half their statements.
    SameModule,
    /// A statement of the module lived in the prior module's file.
    OwnStatement,
    /// The module declares nothing and its setup body starts the modules
    /// the prior module's did. Read by the naming stage only
    /// (`naming::module_names::init_identity::carry_barrels_by_loads`):
    /// such a module is one statement of a shape many share, and the
    /// split files it by the module match's import edges.
    SameLoads,
    /// The module has a prior module's statements and stands where that
    /// module stood, between the same two modules. Read by the naming
    /// stage only (`naming::module_names::init_identity::by_place`): this
    /// is what tells modules of one shape apart.
    SamePlace,
    /// The functions that start the init, matched to prior functions,
    /// started the prior module's init there, and the two modules share
    /// at least half their statements. Read by the naming stage only
    /// (`naming::module_names::init_identity::by_callers`): the callers
    /// say which prior module is meant, so the half is asked of that one
    /// module, as the split asks it.
    SameCallers,
    /// The module's export table has the keys the prior module's table
    /// had. Read by the naming stage only
    /// (`naming::module_names::export_tables`): the keys are the names
    /// the source exported, which no minifier writes anew.
    SameExports,
}

impl InitEvidence {
    /// Whether the evidence names one module: the init itself or half the
    /// statements. A statement that lived in the prior module's file says
    /// only that the module was cut out of that file, and several modules
    /// can say so.
    pub fn names_the_module(self) -> bool {
        matches!(self, InitEvidence::UniqueHash | InitEvidence::SameModule)
    }
}

/// One init held against one prior module.
pub struct InitClaim<'a> {
    /// The code the init runs stands once on both sides, and there it is
    /// the prior module's.
    pub init_is_prior_statement: bool,
    /// The module's statement hashes, sorted.
    pub module: &'a [String],
    /// The prior module's statement hashes, sorted; `None` when no single
    /// prior module is meant.
    pub prior_module: Option<&'a [String]>,
}

/// The evidence that the claim's init is the prior module's init, `None`
/// when only its name or its shape says so. `own_statement_lived_there`
/// answers point 3 of the rule and is asked last.
pub fn init_evidence(
    claim: &InitClaim<'_>,
    own_statement_lived_there: impl FnOnce() -> bool,
) -> Option<InitEvidence> {
    if claim.init_is_prior_statement {
        return Some(InitEvidence::UniqueHash);
    }
    if (claim.prior_module).is_some_and(|prior| same_module(claim.module, prior)) {
        return Some(InitEvidence::SameModule);
    }
    own_statement_lived_there().then_some(InitEvidence::OwnStatement)
}
