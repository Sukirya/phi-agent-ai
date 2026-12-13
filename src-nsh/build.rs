use std::{collections::BTreeMap, env, fmt::Write, fs, path::PathBuf};

fn main() {
    // The Solid catalog is a JSON5 object with TypeScript type assertions.
    // Read the data only so a native build needs neither Bun nor node_modules.
    let path = "../src/i18n/catalog.ts";
    println!("cargo:rerun-if-changed={path}");
    println!("cargo:rerun-if-changed=icons.json");

    let source = fs::read_to_string(path).expect("read src/i18n/catalog.ts");
    let (_, after_messages) = source
        .split_once("export const messages =")
        .expect("messages export");
    let (messages_obj, rest) = after_messages
        .split_once(" as const")
        .expect("messages as const");
    let catalog: BTreeMap<String, [String; 2]> =
        json5::from_str(messages_obj).expect("bilingual messages");

    let mut code =
        String::from("pub fn translations(key: &str) -> [&'static str; 2] {\n    match key {\n");
    for (key, pair) in catalog {
        writeln!(code, "        {key:?} => {pair:?},").unwrap();
    }
    code.push_str("        _ => panic!(\"unknown translation key: {key}\"),\n    }\n}\n\n");

    let (_, after_plurals) = rest
        .split_once("export const pluralMessages =")
        .expect("pluralMessages export");
    let (plurals_obj, _) = after_plurals
        .split_once(" as const")
        .expect("pluralMessages as const");
    let plurals: BTreeMap<String, BTreeMap<String, String>> =
        json5::from_str(plurals_obj).expect("plural messages");

    code.push_str(
        "pub fn plural_translations(key: &str) -> [&'static str; 3] {\n    match key {\n",
    );
    for (key, forms) in plurals {
        let one = forms.get("one").expect("plural one form");
        let other = forms.get("other").expect("plural other form");
        let zh = forms.get("zh").expect("plural zh form");
        writeln!(code, "        {key:?} => [{one:?}, {other:?}, {zh:?}],").unwrap();
    }
    code.push_str("        _ => panic!(\"unknown plural translation key: {key}\"),\n    }\n}\n\n");

    let icons: BTreeMap<String, String> =
        json5::from_str(&fs::read_to_string("icons.json").expect("read icons.json"))
            .expect("parse icons.json");
    code.push_str("pub fn icon_paths(id: &str) -> &'static str {\n    match id {\n");
    for (id, svg) in icons {
        writeln!(code, "        {id:?} => {svg:?},").unwrap();
    }
    code.push_str("        _ => panic!(\"unknown icon id: {id}\"),\n    }\n}\n");

    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("resources.rs"),
        code,
    )
    .expect("write resources.rs");
}
