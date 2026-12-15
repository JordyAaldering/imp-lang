use std::fs;

fn main() {
    println!("cargo:rerun-if-changed=src/stdlib.imp");

    let source = fs::read_to_string("src/stdlib.imp").unwrap();

    let mut env = minijinja::Environment::new();
    env.add_template("stdlib", &source).unwrap();

    let output = env
        .get_template("stdlib")
        .unwrap()
        .render(())
        .unwrap();

    let path = std::env::var("OUT_DIR").unwrap() + "/stdlib.imp";
    fs::write(&path, output).unwrap();

    imp_lang::build::build_module(&path, "stdlib");
}
