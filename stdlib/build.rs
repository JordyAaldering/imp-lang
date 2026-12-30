use std::fs;

fn main() {
    println!("cargo:rerun-if-changed=src/stdlib.imp");
    println!("cargo:rerun-if-env-changed=CARGO_CFG_TARGET_POINTER_WIDTH");

    let source = fs::read_to_string("src/stdlib.imp").unwrap();
    let usize_width: u16 = std::env::var("CARGO_CFG_TARGET_POINTER_WIDTH")
        .expect("CARGO_CFG_TARGET_POINTER_WIDTH is not set")
        .parse()
        .expect("CARGO_CFG_TARGET_POINTER_WIDTH is not an integer");

    let mut env = minijinja::Environment::new();
    env.add_template("stdlib", &source).unwrap();

    let output = env
        .get_template("stdlib")
        .unwrap()
        .render(minijinja::context! { usize_width })
        .unwrap();

    let path = std::env::var("OUT_DIR").unwrap() + "/stdlib.imp";
    fs::write(&path, output).unwrap();

    imp_lang::build::build_module(&path, "stdlib");
}
