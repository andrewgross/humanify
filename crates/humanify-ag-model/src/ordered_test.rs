use crate::ordered::OrderedMap;

#[test]
fn keys_are_written_in_insertion_order_and_a_reset_keeps_its_place() {
    let mut m: OrderedMap<u64> = OrderedMap::new();
    m.set("zeta", 1u64);
    m.set("10", 2u64);
    m.set("alpha", 3u64);
    m.set("zeta", 4u64);
    assert_eq!(
        serde_json::to_string(&m).unwrap(),
        r#"{"zeta":4,"10":2,"alpha":3}"#
    );
}

#[test]
fn spread_overwrites_in_place_and_appends_new_keys() {
    let mut a: OrderedMap<u64> = vec![("a".to_string(), 1), ("b".to_string(), 2)].into();
    a.spread(&vec![("b".to_string(), 5), ("c".to_string(), 6)].into());
    assert_eq!(serde_json::to_string(&a).unwrap(), r#"{"a":1,"b":5,"c":6}"#);
}

#[test]
fn bump_counts_a_key_and_keeps_first_seen_order() {
    let mut by_name: Vec<(String, usize)> = Vec::new();
    for key in ["zeta", "alpha", "zeta"] {
        crate::ordered::bump(&mut by_name, key);
    }
    assert_eq!(by_name, [("zeta".to_string(), 2), ("alpha".to_string(), 1)]);
    let mut by_number: Vec<(u32, u64)> = Vec::new();
    for key in [7u32, 3, 7, 7] {
        crate::ordered::bump(&mut by_number, &key);
    }
    assert_eq!(by_number, [(7, 3), (3, 1)]);
}

/// A record read through the key index is the one entry-by-entry
/// assignment builds: a repeated key keeps its slot and takes the last
/// value, an array-index key goes ahead of the others, wherever it comes.
#[test]
fn a_record_read_whole_is_the_record_assigned_entry_by_entry() {
    use crate::ordered::{JsRecord, js_assign};
    let cases: [&[&str]; 6] = [
        &[],
        &["b", "a", "b", "c", "a"],
        &["b", "a", "10", "b", "2", "a", "10", "c"],
        &["7", "3", "7"],
        &["01", "1", "-1", "01", "4294967295", "4294967294"],
        &["", "a", "", "0", ""],
    ];
    for keys in cases {
        let entries = || keys.iter().enumerate().map(|(n, k)| (k.to_string(), n));
        let mut assigned = Vec::new();
        for (key, value) in entries() {
            js_assign(&mut assigned, key, value);
        }
        let collected: JsRecord<usize> = entries().collect();
        assert_eq!(collected.0, assigned, "{keys:?}");
        let text: Vec<String> = entries().map(|(k, v)| format!("{k:?}:{v}")).collect();
        let read: JsRecord<usize> =
            serde_json::from_str(&format!("{{{}}}", text.join(","))).unwrap();
        assert_eq!(read.0, assigned, "{keys:?}");
    }
}
