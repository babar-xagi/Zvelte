// Compile a single in-memory component. The CLI and disk I/O are excluded.
use std::{env, fs, hint::black_box, time::Instant};
use zvelte::{compiler::js_codegen::JsCodegen, config::AppConfig,
    fast_hash::fast_map, semantic::analyzer::validate_component, source::parser::parse_component};
fn main() {
    let path = env::args().nth(1).unwrap();
    let source = fs::read_to_string(path).unwrap();
    let cfg = AppConfig::default();
    let imports = fast_map();
    for batch in 0..40 {
        let start = Instant::now();
        for _ in 0..10 {
            let c = parse_component(black_box(&source)).unwrap();
            validate_component(&c, &cfg, &imports).unwrap();
            let result = JsCodegen::new(&c,"Benchmark")
                .generate_with_styles(&cfg.tailwind,&cfg.unocss,None).unwrap();
            black_box(result);
        }
        if batch >= 10 { println!("{}", start.elapsed().as_secs_f64()*100.0); }
    }
}
