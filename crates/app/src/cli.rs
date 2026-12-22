mod icon_gen;

use config::Config;
use engine_core::{Engine, EngineConfig, InputMethod, ToneRule};
use std::path::Path;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        print_usage();
        return;
    }

    let mut method = InputMethod::SimpleTelex;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--method" => {
                i += 1;
                if i < args.len() {
                    method = match args[i].as_str() {
                        "telex" => InputMethod::Telex,
                        "vni" => InputMethod::Vni,
                        _ => InputMethod::SimpleTelex,
                    };
                }
            }
            "--test" => {
                i += 1;
                if i < args.len() {
                    let mut eng = Engine::new(EngineConfig {
                        method,
                        tone_rule: ToneRule::Modern,
                        bilingual_auto_restore: true,
                        ..EngineConfig::default()
                    });
                    println!("{}", eng.process_str(&args[i]));
                    return;
                }
            }
            "--bench" => {
                run_bench();
                return;
            }
            "--config-path" => {
                println!("{}", Config::config_path().display());
                return;
            }
            "--gen-icon" => {
                i += 1;
                if i < args.len() {
                    if let Err(e) = icon_gen::generate_ico(Path::new(&args[i])) {
                        eprintln!("Failed to generate icon: {e}");
                        std::process::exit(1);
                    }
                    println!("Generated {}", args[i]);
                    return;
                }
            }
            "--help" | "-h" => {
                print_usage();
                return;
            }
            _ => {}
        }
        i += 1;
    }

    print_usage();
}

fn print_usage() {
    println!("leak-key-cli v0.1");
    println!("  --test \"<raw_input>\" [--method simple-telex|telex|vni]");
    println!("  --bench");
    println!("  --config-path");
    println!("  --gen-icon <output.ico>");
}

fn run_bench() {
    let corpus: &[(&str, &str)] = &[
        ("xin chaof thees giowis", "xin chào thế giới"),
        (
            "minhf ddang fix bug server bawngf rust",
            "mình đang fix bug server bằng rust",
        ),
        (
            "hoom nay deploy leen server production or staging",
            "hôm nay deploy lên server production or staging",
        ),
        (
            "tooi sex ddi",
            "tôi sẽ đi",
        ),
        (
            "minhf sex fix bug trong car duwj ans",
            "mình sẽ fix bug trong cả dự án",
        ),
        (
            "xe oo too",
            "xe ô tô",
        ),
        (
            "is this my car and it has too many files in git root ",
            "is this my car and it has too many files in git root ",
        ),
        (
            "car nhaf ddi oo too max nguoonf",
            "cả nhà đi ô tô mã nguồn",
        ),
        (
            "xem https://github.com/rust-lang/rust vaof C:\\Users\\test_user myVarName",
            "xem https://github.com/rust-lang/rust vào C:\\Users\\test_user myVarName",
        ),
        (
            "struct async await impl cargo test release build",
            "struct async await impl cargo test release build",
        ),
        (
            "dduwowngf ddi hoaf binhf thuyr khoer nguowif tuowi",
            "đường đi hòa bình thủy khỏe người tươi",
        ),
        (
            "team sex lamf, chuaw cos ai dduaw link ",
            "team sẽ làm, chưa có ai đưa link ",
        ),
        (
            "This is how you turn off more of those things ",
            "This is how you turn off more of those things ",
        ),
    ];

    // 1. Accuracy check across entire corpus
    let mut passed = 0usize;
    for &(input, expected) in corpus {
        let mut eng = Engine::new(EngineConfig::default());
        let actual = eng.process_str(input);
        if actual == expected {
            passed += 1;
        } else {
            eprintln!("FAIL: `{input}` -> `{actual}` (expected `{expected}`)");
        }
    }

    // 2. Micro-benchmark > 100,000 keystrokes
    let total_corpus_chars: usize = corpus.iter().map(|(s, _)| s.chars().count() + 1).sum();
    let rounds = (120_000 / total_corpus_chars).max(1);
    let mut total_keys = 0usize;
    let mut latencies_ns: Vec<u64> = Vec::with_capacity(rounds * total_corpus_chars);

    let mut eng = Engine::new(EngineConfig::default());
    let wall_start = Instant::now();
    for _ in 0..rounds {
        for &(input, _) in corpus {
            eng.reset_sentence();
            for ch in input.chars() {
                let t0 = Instant::now();
                let out = eng.process_char(ch);
                std::hint::black_box(out);
                latencies_ns.push(t0.elapsed().as_nanos() as u64);
                total_keys += 1;
            }
        }
    }
    let wall_elapsed = wall_start.elapsed();

    latencies_ns.sort_unstable();
    let sum_ns: u128 = latencies_ns.iter().map(|&v| v as u128).sum();
    let mean_ns = sum_ns / (latencies_ns.len().max(1) as u128);
    let p95_ns = latencies_ns[(latencies_ns.len() * 95) / 100];
    let p99_ns = latencies_ns[(latencies_ns.len() * 99) / 100];

    println!("Corpus accuracy: {}/{} passed", passed, corpus.len());
    println!(
        "Simulated keystrokes: {} in {:.2?}",
        total_keys, wall_elapsed
    );
    println!(
        "Engine latency/key: mean = {:.3} us, p95 = {:.3} us, p99 = {:.3} us",
        mean_ns as f64 / 1000.0,
        p95_ns as f64 / 1000.0,
        p99_ns as f64 / 1000.0
    );

    if passed != corpus.len() {
        std::process::exit(1);
    }
}
