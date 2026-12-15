//! Deterministic policy checkpoint loading, masked rollout, and training smoke tests.

#![forbid(unsafe_code)]

use color_cube_rl::{
    evaluate_policy, evaluate_random_baseline, load_checkpoint, train_curriculum, TrainConfig,
};
use std::path::PathBuf;

fn checkpoint_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("models/cube_policy.json")
}

#[test]
fn committed_checkpoint_solves_short_scrambles() {
    let path = checkpoint_path();
    let net = load_checkpoint(&path).expect("committed models/cube_policy.json must load");

    let d1 = evaluate_policy(&net, 1, 100, 4, 2001);
    let d2 = evaluate_policy(&net, 2, 100, 8, 2002);
    let d3 = evaluate_policy(&net, 3, 100, 12, 2003);
    let rand3 = evaluate_random_baseline(3, 100, 12, 2003);

    assert!(
        d1.solve_rate >= 0.99,
        "expected >=99% solve rate at depth 1, got {:.2}",
        d1.solve_rate
    );
    assert!(
        d2.solve_rate >= 0.85,
        "expected >=85% solve rate at depth 2, got {:.2}",
        d2.solve_rate
    );
    assert!(
        d3.solve_rate >= 0.70,
        "expected >=70% solve rate at depth 3, got {:.2}",
        d3.solve_rate
    );
    assert!(
        d3.solve_rate > rand3.solve_rate,
        "learned policy ({:.2}) must outperform random walk ({:.2})",
        d3.solve_rate,
        rand3.solve_rate
    );
}

#[test]
fn deterministic_training_reduces_loss() {
    let config = TrainConfig {
        seed: 7,
        hidden_dim: 16,
        max_depth: 2,
        steps: 80,
        batch_size: 16,
        learning_rate: 0.01,
        value_loss_coef: 0.5,
    };

    let (net_a, summary_a) = train_curriculum(&config);
    let (net_b, summary_b) = train_curriculum(&config);

    assert_eq!(
        net_a.w1, net_b.w1,
        "training must be bit-for-bit deterministic"
    );
    assert!(
        summary_a.final_loss.total_loss < summary_a.initial_loss.total_loss,
        "expected loss to decrease: initial={:.4}, final={:.4}",
        summary_a.initial_loss.total_loss,
        summary_a.final_loss.total_loss
    );
    assert_eq!(
        summary_a.final_loss.total_loss.to_bits(),
        summary_b.final_loss.total_loss.to_bits()
    );
}
