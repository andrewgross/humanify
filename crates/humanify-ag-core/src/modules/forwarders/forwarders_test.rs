//! Entry files, in bundles of a few modules.

use super::name_by_target;
use crate::hash::serialize::SymbolTables;
use crate::ingest::Ingest;
use crate::modules::{FactoryRecord, NameSource, classify_bun_modules};

const HELPER: &str = "var x=(q,m)=>()=>(m||q((m={exports:{}}).exports,m),m.exports);";

fn classify(modules: &str) -> Vec<FactoryRecord> {
    let text = format!("{HELPER}{modules}");
    let allocator = oxc_allocator::Allocator::default();
    let ingest = Ingest::parse(&allocator, &text, "input.js");
    let tables = SymbolTables::build(ingest.semantic());
    classify_bun_modules(&text, ingest.program, ingest.semantic(), None, &tables)
        .expect("a bundle")
        .factories
}

fn hash_of(modules: &str, factory: &str) -> String {
    let found = classify(modules);
    let record = found.iter().find(|f| f.factory_var == factory);
    record.expect("a factory").structural_hash.clone()
}

const REACT: &str = "var a=x((e)=>{e.useState=1});var b=x((e,m)=>{m.exports=a()});";
const RETRY: &str = "var c=x((e)=>{e.retry=()=>2});var d=x((e,m)=>{m.exports=c()});";

#[test]
fn entry_files_of_two_packages_have_two_hashes() {
    let both = format!("{REACT}{RETRY}");
    assert_ne!(hash_of(&both, "b"), hash_of(&both, "d"));
}

#[test]
fn an_entry_file_keeps_its_hash_when_another_one_goes() {
    let both = format!("{RETRY}{REACT}");
    assert_eq!(hash_of(&both, "b"), hash_of(REACT, "b"));
}

#[test]
fn an_entry_file_of_an_entry_file_has_a_hash_of_its_own() {
    let modules = format!("{REACT}var f=x((e,m)=>{{m.exports=b()}});");
    assert_ne!(hash_of(&modules, "f"), hash_of(&modules, "b"));
}

#[test]
fn entry_files_in_a_circle_are_left_alone() {
    let circle = "var a=x((e,m)=>{m.exports=b()});var b=x((e,m)=>{m.exports=a()});";
    assert_eq!(hash_of(circle, "a"), hash_of(circle, "b"));
}

#[test]
fn an_entry_file_is_of_the_package_it_hands_on() {
    let mut factories = classify(REACT);
    factories[0].name = Some("react".into());
    factories[0].name_source = Some(NameSource::Index);
    factories[0].name_origin = Some(NameSource::Index);
    factories[1].name = Some("lib_00000000".into());
    factories[1].name_source = Some(NameSource::Fallback);
    assert_eq!(name_by_target(&mut factories), 1);
    assert_eq!(factories[1].name.as_deref(), Some("react"));
}

#[test]
fn an_entry_file_stands_in_its_package_not_in_a_folder_of_it() {
    for (folder, package) in [("react/cjs", "react"), ("@azure/core/dist", "@azure/core")] {
        let mut factories = classify(REACT);
        factories[0].name = Some(folder.into());
        factories[0].name_source = Some(NameSource::Index);
        factories[1].name = Some("lib_00000000".into());
        factories[1].name_source = Some(NameSource::Fallback);
        name_by_target(&mut factories);
        assert_eq!(factories[1].name.as_deref(), Some(package));
    }
}

#[test]
fn the_model_s_guess_for_an_entry_file_gives_way() {
    let mut factories = classify(REACT);
    factories[0].name = Some("react".into());
    factories[0].name_source = Some(NameSource::Llm);
    factories[1].name = Some("tiny-uuid".into());
    factories[1].name_source = Some(NameSource::Llm);
    assert_eq!(name_by_target(&mut factories), 0);
    assert_eq!(factories[1].name.as_deref(), Some("react"));
}
