//! The add-menu catalogue held to the engine's rule schema.

use openprocyon_editor::mission::catalogue::{Catalogue, OriginFilter, Query, Role, UNSORTED};

fn schema_names() -> Vec<(String, bool)> {
    openprocyon::authoring::rule_schema()["types"].as_array().unwrap().iter().map(|t| (t["name"].as_str().unwrap().to_string(), t["role"] == "condition")).collect()
}

#[test]
fn every_schema_type_appears_exactly_once() {
    let cat = Catalogue::engine();
    let schema = schema_names();
    assert_eq!(cat.entries.len(), schema.len());
    for (name, cond) in &schema {
        let role = if *cond { Role::Condition } else { Role::Action };
        let n = cat.entries.iter().filter(|e| e.name == *name && e.role == role).count();
        assert_eq!(n, 1, "{name} appears {n} times");
    }
    let unsorted: Vec<_> = cat.entries.iter().filter(|e| e.area == UNSORTED).map(|e| &e.name).collect();
    assert!(unsorted.is_empty(), "Types the schema gives no area: {unsorted:?}");
}

#[test]
fn the_areas_are_the_schemas_in_its_order() {
    let schema = openprocyon::authoring::rule_schema();
    let cat = Catalogue::engine();
    let titles: Vec<&str> = schema["areas"].as_array().unwrap().iter().map(|a| a.as_str().unwrap()).collect();
    assert_eq!(cat.area_order[..titles.len()], titles[..]);
    assert_eq!(cat.area_order.last().map(String::as_str), Some(UNSORTED));
    let listed: Vec<&str> = cat.areas(Role::Action).into_iter().map(|(a, _)| a).collect();
    assert!(listed.windows(2).all(|w| titles.iter().position(|t| *t == w[0]) < titles.iter().position(|t| *t == w[1])), "{listed:?}");
}

#[test]
fn an_area_the_list_lacks_still_shows_its_types() {
    let v = serde_json::json!({"types": [{"name": "X", "area": "New", "role": "action"}, {"name": "Y", "area": "Old", "role": "action"}, {"name": "Z", "role": "action"}], "areas": ["Old"]});
    let cat = Catalogue::from_json(&v);
    assert_eq!(cat.area_order, ["Old", "New", UNSORTED]);
    assert_eq!(cat.areas(Role::Action), [("Old", 1), ("New", 1), (UNSORTED, 1)]);
}

#[test]
fn the_origin_flag_follows_the_schema() {
    let cat = Catalogue::engine();
    for e in &cat.entries {
        assert_eq!(e.engine, e.name.starts_with("OP "), "{}", e.name);
    }
    let mut q = Query::new(Role::Action);
    q.origin = OriginFilter::Engine;
    assert!(cat.search(&q).iter().all(|e| e.engine));
}

#[test]
fn search_matches_substring_and_word_start() {
    let cat = Catalogue::engine();
    let mut q = Query::new(Role::Action);
    q.text = "wait".into();
    assert!(cat.search(&q).iter().any(|e| e.name == "OP Wait"));
    // word start on the area: "nis" finds Camera and NIS entries
    q.text = "nis".into();
    assert!(cat.search(&q).iter().any(|e| e.area.contains("NIS")));
    // a substring inside a word of the name
    q.text = "ctory".into();
    assert!(cat.search(&q).iter().any(|e| e.name.contains("Victory")));
    // all tokens must match
    q.text = "op zzzz".into();
    assert!(cat.search(&q).is_empty());
    // roles do not mix
    q.role = Role::Condition;
    q.text = "any of".into();
    assert!(cat.search(&q).iter().any(|e| e.name == "OP Any Of"));
}
