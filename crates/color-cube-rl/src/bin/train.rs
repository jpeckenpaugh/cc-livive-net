//! Deterministic CLI trainer for the `color-cube-rl` policy/value network.
//!
//! Usage:
//! `cargo run --release -p color-cube-rl --bin train -- --steps 1500 --out models/cube_policy.json`
//! `cargo run --release -p color-cube-rl --bin train -- --smoke`

#![forbid(unsafe_code)]

use color_cube_rl::{
    evaluate_policy, evaluate_random_baseline, save_checkpoint, train_curriculum, TrainConfig,
};
use std::env;
use std::path::PathBuf;

fn main() {
    let mut config = TrainConfig::default();
    let mut out_path: Option<PathBuf> = None;
    let mut args = env::args().skip(1);

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--smoke" => {
                config.steps = 60;
                config.max_depth = 3;
            }
            "--steps" => {
                if let Some(val) = args.next() {
                    config.steps = val.parse().expect("valid --steps integer");
                }
            }
            "--max-depth" => {
                if let Some(val) = args.next() {
                    config.max_depth = val.parse().expect("valid --max-depth integer");
                }
            }
            "--seed" => {
                if let Some(val) = args.next() {
                    config.seed = val.parse().expect("valid --seed integer");
                }
            }
            "--hidden-dim" => {
                if let Some(val) = args.next() {
                    config.hidden_dim = val.parse().expect("valid --hidden-dim integer");
                }
            }
            "--out" => {
                if let Some(val) = args.next() {
                    out_path = Some(PathBuf::from(val));
                }
            }
            other => {
                eprintln!("unknown argument: {other}");
                std::process::exit(2);
            }
        }
    }

    let (net, summary) = train_curriculum(&config);
    println!(
        "trained steps={} max_depth={} initial_loss={:.4} final_loss={:.4} (policy={:.4}, value={:.4})",
        summary.steps,
        config.max_depth,
        summary.initial_loss.total_loss,
        summary.final_loss.total_loss,
        summary.final_loss.policy_loss,
        summary.final_loss.value_loss,
    );

    for depth in 1..=config.max_depth.min(5) {
        let policy = evaluate_policy(&net, depth, 100, depth * 3 + 4, 1000 + depth as u64);
        let random = evaluate_random_baseline(depth, 100, depth * 3 + 4, 1000 + depth as u64);
        println!(
            "eval depth={depth}: policy={:.0}% (mean {:.2} moves) vs random={:.0}%",
            policy.solve_rate * 100.0,
            policy.mean_solved_moves,
            random.solve_rate * 100.0,
        );
    }

    if let Some(path) = out_path {
        save_checkpoint(&net, &config, &summary, &path).expect("write checkpoint");
        println!("saved checkpoint to {}", path.display());
    }
}
