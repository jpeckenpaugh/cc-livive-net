//! Deterministic pure-Rust Reinforcement Learning policy/value trainer and
//! checkpoint evaluator for [`color_cube`].
//!
//! Operates directly on the canonical 324-float one-hot observation
//! ([`N_OBSERVATIONS`]) and 18-action canonical mask ([`N_MOVES`]) with zero
//! external dependencies.

#![forbid(unsafe_code)]

use color_cube::{Cube, Move, N_MOVES, N_OBSERVATIONS};
use std::fs;
use std::path::Path;

/// Reward awarded upon reaching [`Cube::SOLVED`].
pub const SOLVED_REWARD: f32 = 1.0;
/// Per-step penalty encouraging shorter solutions.
pub const STEP_PENALTY: f32 = -0.01;

/// Deterministic SplitMix64 PRNG matching the core crate's reproducibility ethos.
#[derive(Clone, Debug)]
pub struct Rng {
    state: u64,
}

impl Rng {
    /// Creates a new generator from `seed`.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Returns the next pseudorandom `u64`.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Returns a uniform `f32` in `[0.0, 1.0)`.
    pub fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }

    /// Returns a uniform `usize` in `0..bound`.
    pub fn gen_range(&mut self, bound: usize) -> usize {
        debug_assert!(bound > 0);
        (self.next_u64() as usize) % bound
    }
}

/// Hyperparameters for curriculum policy/value training.
#[derive(Clone, Debug)]
pub struct TrainConfig {
    /// Deterministic PRNG seed.
    pub seed: u64,
    /// Hidden layer width of the MLP.
    pub hidden_dim: usize,
    /// Maximum scramble depth in the curriculum (`1..=max_depth`).
    pub max_depth: usize,
    /// Number of gradient update steps.
    pub steps: usize,
    /// Mini-batch size per optimizer step.
    pub batch_size: usize,
    /// Learning rate for [`AdamOptimizer`].
    pub learning_rate: f32,
    /// Weight on the value MSE loss relative to policy cross-entropy loss.
    pub value_loss_coef: f32,
}

impl Default for TrainConfig {
    fn default() -> Self {
        Self {
            seed: 42,
            hidden_dim: 32,
            max_depth: 6,
            steps: 1500,
            batch_size: 32,
            learning_rate: 0.005,
            value_loss_coef: 0.5,
        }
    }
}

/// Loss breakdown for a single training step.
#[derive(Clone, Copy, Debug)]
pub struct LossMetrics {
    /// Masked policy cross-entropy loss.
    pub policy_loss: f32,
    /// Mean-squared error on discounted return-to-go.
    pub value_loss: f32,
    /// Combined objective `policy_loss + value_loss_coef * value_loss`.
    pub total_loss: f32,
}

/// Summary of a completed curriculum training run.
#[derive(Clone, Debug)]
pub struct TrainSummary {
    /// Initial step loss.
    pub initial_loss: LossMetrics,
    /// Final step loss.
    pub final_loss: LossMetrics,
    /// Total gradient steps executed.
    pub steps: usize,
}

/// Evaluation metrics comparing a policy against a baseline on seeded scrambles.
#[derive(Clone, Copy, Debug)]
pub struct EvalReport {
    /// Number of episodes evaluated.
    pub episodes: usize,
    /// Number of episodes solved within `max_steps`.
    pub solved: usize,
    /// Solve rate in `[0.0, 1.0]`.
    pub solve_rate: f32,
    /// Mean moves taken across solved episodes (or `0.0` if none solved).
    pub mean_solved_moves: f32,
}

/// Two-layer MLP policy/value network over the 324-float observation vector.
#[derive(Clone, Debug)]
pub struct PolicyValueNet {
    /// Hidden layer width.
    pub hidden_dim: usize,
    /// Input-to-hidden weights `[hidden_dim * N_OBSERVATIONS]`.
    pub w1: Vec<f32>,
    /// Hidden biases `[hidden_dim]`.
    pub b1: Vec<f32>,
    /// Hidden-to-policy logits weights `[N_MOVES * hidden_dim]`.
    pub w_policy: Vec<f32>,
    /// Policy logit biases `[N_MOVES]`.
    pub b_policy: [f32; N_MOVES],
    /// Hidden-to-value weights `[hidden_dim]`.
    pub w_value: Vec<f32>,
    /// Value bias scalar.
    pub b_value: f32,
}

/// Parameter gradients matching [`PolicyValueNet`].
#[derive(Clone, Debug)]
pub struct Gradients {
    /// Gradient for `w1`.
    pub w1: Vec<f32>,
    /// Gradient for `b1`.
    pub b1: Vec<f32>,
    /// Gradient for `w_policy`.
    pub w_policy: Vec<f32>,
    /// Gradient for `b_policy`.
    pub b_policy: [f32; N_MOVES],
    /// Gradient for `w_value`.
    pub w_value: Vec<f32>,
    /// Gradient for `b_value`.
    pub b_value: f32,
}

impl Gradients {
    fn zeros(hidden_dim: usize) -> Self {
        Self {
            w1: vec![0.0; hidden_dim * N_OBSERVATIONS],
            b1: vec![0.0; hidden_dim],
            w_policy: vec![0.0; N_MOVES * hidden_dim],
            b_policy: [0.0; N_MOVES],
            w_value: vec![0.0; hidden_dim],
            b_value: 0.0,
        }
    }

    fn zero_out(&mut self) {
        self.w1.fill(0.0);
        self.b1.fill(0.0);
        self.w_policy.fill(0.0);
        self.b_policy = [0.0; N_MOVES];
        self.w_value.fill(0.0);
        self.b_value = 0.0;
    }

    fn scale(&mut self, factor: f32) {
        for g in &mut self.w1 {
            *g *= factor;
        }
        for g in &mut self.b1 {
            *g *= factor;
        }
        for g in &mut self.w_policy {
            *g *= factor;
        }
        for g in &mut self.b_policy {
            *g *= factor;
        }
        for g in &mut self.w_value {
            *g *= factor;
        }
        self.b_value *= factor;
    }
}

/// Adam optimizer state for [`PolicyValueNet`].
#[derive(Clone, Debug)]
pub struct AdamOptimizer {
    lr: f32,
    beta1: f32,
    beta2: f32,
    eps: f32,
    step_count: u32,
    m_w1: Vec<f32>,
    v_w1: Vec<f32>,
    m_b1: Vec<f32>,
    v_b1: Vec<f32>,
    m_wp: Vec<f32>,
    v_wp: Vec<f32>,
    m_bp: [f32; N_MOVES],
    v_bp: [f32; N_MOVES],
    m_wv: Vec<f32>,
    v_wv: Vec<f32>,
    m_bv: f32,
    v_bv: f32,
}

impl AdamOptimizer {
    /// Creates a new Adam optimizer for a network with `hidden_dim` hidden units.
    #[must_use]
    pub fn new(hidden_dim: usize, lr: f32) -> Self {
        Self {
            lr,
            beta1: 0.9,
            beta2: 0.999,
            eps: 1e-8,
            step_count: 0,
            m_w1: vec![0.0; hidden_dim * N_OBSERVATIONS],
            v_w1: vec![0.0; hidden_dim * N_OBSERVATIONS],
            m_b1: vec![0.0; hidden_dim],
            v_b1: vec![0.0; hidden_dim],
            m_wp: vec![0.0; N_MOVES * hidden_dim],
            v_wp: vec![0.0; N_MOVES * hidden_dim],
            m_bp: [0.0; N_MOVES],
            v_bp: [0.0; N_MOVES],
            m_wv: vec![0.0; hidden_dim],
            v_wv: vec![0.0; hidden_dim],
            m_bv: 0.0,
            v_bv: 0.0,
        }
    }

    /// Applies one Adam update step to `net` using `grads`.
    pub fn step(&mut self, net: &mut PolicyValueNet, grads: &Gradients) {
        self.step_count += 1;
        let t = self.step_count as i32;
        let bc1 = 1.0 - self.beta1.powi(t);
        let bc2 = 1.0 - self.beta2.powi(t);

        let update_slice = |params: &mut [f32], gs: &[f32], ms: &mut [f32], vs: &mut [f32]| {
            for i in 0..params.len() {
                let g = gs[i];
                ms[i] = self.beta1 * ms[i] + (1.0 - self.beta1) * g;
                vs[i] = self.beta2 * vs[i] + (1.0 - self.beta2) * g * g;
                let m_hat = ms[i] / bc1;
                let v_hat = vs[i] / bc2;
                params[i] -= self.lr * m_hat / (v_hat.sqrt() + self.eps);
            }
        };

        update_slice(&mut net.w1, &grads.w1, &mut self.m_w1, &mut self.v_w1);
        update_slice(&mut net.b1, &grads.b1, &mut self.m_b1, &mut self.v_b1);
        update_slice(
            &mut net.w_policy,
            &grads.w_policy,
            &mut self.m_wp,
            &mut self.v_wp,
        );
        update_slice(
            &mut net.b_policy,
            &grads.b_policy,
            &mut self.m_bp,
            &mut self.v_bp,
        );
        update_slice(
            &mut net.w_value,
            &grads.w_value,
            &mut self.m_wv,
            &mut self.v_wv,
        );

        let g = grads.b_value;
        self.m_bv = self.beta1 * self.m_bv + (1.0 - self.beta1) * g;
        self.v_bv = self.beta2 * self.v_bv + (1.0 - self.beta2) * g * g;
        let m_hat = self.m_bv / bc1;
        let v_hat = self.v_bv / bc2;
        net.b_value -= self.lr * m_hat / (v_hat.sqrt() + self.eps);
    }
}

/// Computes a masked softmax over 18 action logits.
#[must_use]
pub fn masked_softmax(logits: &[f32; N_MOVES], mask: &[f32; N_MOVES]) -> [f32; N_MOVES] {
    let mut max_logit = f32::NEG_INFINITY;
    for i in 0..N_MOVES {
        if mask[i] > 0.0 && logits[i] > max_logit {
            max_logit = logits[i];
        }
    }
    let mut probs = [0.0f32; N_MOVES];
    let mut sum = 0.0f32;
    for i in 0..N_MOVES {
        if mask[i] > 0.0 {
            let e = (logits[i] - max_logit).exp();
            probs[i] = e;
            sum += e;
        }
    }
    if sum > 0.0 {
        for p in &mut probs {
            *p /= sum;
        }
    }
    probs
}

impl PolicyValueNet {
    /// Initializes weights deterministically using He/Xavier-style scaling.
    #[must_use]
    pub fn new(hidden_dim: usize, seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let scale1 = (2.0 / N_OBSERVATIONS as f32).sqrt();
        let scale2 = (1.0 / hidden_dim as f32).sqrt();

        let w1 = (0..hidden_dim * N_OBSERVATIONS)
            .map(|_| (rng.next_f32() * 2.0 - 1.0) * scale1)
            .collect();
        let b1 = vec![0.0; hidden_dim];
        let w_policy = (0..N_MOVES * hidden_dim)
            .map(|_| (rng.next_f32() * 2.0 - 1.0) * scale2)
            .collect();
        let b_policy = [0.0; N_MOVES];
        let w_value = (0..hidden_dim)
            .map(|_| (rng.next_f32() * 2.0 - 1.0) * scale2)
            .collect();

        Self {
            hidden_dim,
            w1,
            b1,
            w_policy,
            b_policy,
            w_value,
            b_value: 0.0,
        }
    }

    /// Forward pass returning `(hidden_activations, policy_logits, value)`.
    #[must_use]
    pub fn forward(&self, obs: &[f32; N_OBSERVATIONS]) -> (Vec<f32>, [f32; N_MOVES], f32) {
        let mut hidden = vec![0.0f32; self.hidden_dim];
        for (h, out) in hidden.iter_mut().enumerate() {
            let row = &self.w1[h * N_OBSERVATIONS..(h + 1) * N_OBSERVATIONS];
            let mut acc = self.b1[h];
            for (x, &w) in obs.iter().zip(row.iter()) {
                if *x != 0.0 {
                    acc += w * *x;
                }
            }
            *out = acc.max(0.0); // ReLU
        }

        let mut logits = self.b_policy;
        for (a, logit) in logits.iter_mut().enumerate() {
            let row = &self.w_policy[a * self.hidden_dim..(a + 1) * self.hidden_dim];
            let mut acc = *logit;
            for (&h_val, &w) in hidden.iter().zip(row.iter()) {
                acc += w * h_val;
            }
            *logit = acc;
        }

        let mut value = self.b_value;
        for (&h_val, &w) in hidden.iter().zip(self.w_value.iter()) {
            value += w * h_val;
        }

        (hidden, logits, value)
    }

    /// Selects the highest-probability legal move under `mask`.
    #[must_use]
    pub fn select_greedy_action(&self, obs: &[f32; N_OBSERVATIONS], mask: &[f32; N_MOVES]) -> Move {
        let (_, logits, _) = self.forward(obs);
        let probs = masked_softmax(&logits, mask);
        let mut best_idx = 0usize;
        let mut best_prob = -1.0f32;
        for (i, &p) in probs.iter().enumerate() {
            if mask[i] > 0.0 && p > best_prob {
                best_prob = p;
                best_idx = i;
            }
        }
        Move::from_index(best_idx as u8).expect("action index is in 0..18")
    }

    /// Accumulates gradients for one `(obs, mask, target_action, target_value)` sample.
    pub fn backward_sample(
        &self,
        obs: &[f32; N_OBSERVATIONS],
        mask: &[f32; N_MOVES],
        target_action: usize,
        target_value: f32,
        value_loss_coef: f32,
        grads: &mut Gradients,
    ) -> LossMetrics {
        let (hidden, logits, value) = self.forward(obs);
        let probs = masked_softmax(&logits, mask);

        let p_target = probs[target_action].max(1e-7);
        let policy_loss = -p_target.ln();
        let val_err = value - target_value;
        let value_loss = 0.5 * val_err * val_err;
        let total_loss = policy_loss + value_loss_coef * value_loss;

        // dL / dlogits
        let mut d_logits = [0.0f32; N_MOVES];
        for a in 0..N_MOVES {
            if mask[a] > 0.0 {
                d_logits[a] = probs[a] - if a == target_action { 1.0 } else { 0.0 };
            }
        }

        // dL / dvalue
        let d_value = value_loss_coef * val_err;

        // Policy head & value head gradients + backprop into hidden
        let mut d_hidden = vec![0.0f32; self.hidden_dim];
        for (a, &dl) in d_logits.iter().enumerate() {
            grads.b_policy[a] += dl;
            let row_offset = a * self.hidden_dim;
            for h in 0..self.hidden_dim {
                grads.w_policy[row_offset + h] += dl * hidden[h];
                d_hidden[h] += dl * self.w_policy[row_offset + h];
            }
        }

        grads.b_value += d_value;
        for h in 0..self.hidden_dim {
            grads.w_value[h] += d_value * hidden[h];
            d_hidden[h] += d_value * self.w_value[h];
        }

        // ReLU backward + input layer gradients (exploiting sparse one-hot obs)
        for h in 0..self.hidden_dim {
            if hidden[h] > 0.0 {
                let dh = d_hidden[h];
                grads.b1[h] += dh;
                let row_offset = h * N_OBSERVATIONS;
                for (i, &x) in obs.iter().enumerate() {
                    if x != 0.0 {
                        grads.w1[row_offset + i] += dh * x;
                    }
                }
            }
        }

        LossMetrics {
            policy_loss,
            value_loss,
            total_loss,
        }
    }
}

/// Generates a scrambled cube of exact `depth` moves from [`Cube::SOLVED`] and
/// returns `(scrambled_cube, inverse_of_last_move)`.
#[must_use]
pub fn sample_curriculum_state(rng: &mut Rng, depth: usize) -> (Cube, Move) {
    let mut cube = Cube::SOLVED;
    let mut last: Option<Move> = None;
    let mut mask = [0.0f32; N_MOVES];

    for _ in 0..depth {
        cube.write_canonical_mask(last, &mut mask);
        let legal: Vec<usize> = (0..N_MOVES).filter(|&i| mask[i] > 0.0).collect();
        let action = legal[rng.gen_range(legal.len())];
        let mv = Move::from_index(action as u8).expect("action in 0..18");
        cube.apply(mv);
        last = Some(mv);
    }

    let target = last.expect("curriculum depth must be >= 1").inverse();
    (cube, target)
}

/// Trains a [`PolicyValueNet`] over curriculum scramble depths `1..=config.max_depth`.
#[must_use]
pub fn train_curriculum(config: &TrainConfig) -> (PolicyValueNet, TrainSummary) {
    let mut net = PolicyValueNet::new(config.hidden_dim, config.seed);
    let mut optimizer = AdamOptimizer::new(config.hidden_dim, config.learning_rate);
    let mut grads = Gradients::zeros(config.hidden_dim);
    let mut rng = Rng::new(config.seed.wrapping_add(1));

    let mut obs = [0.0f32; N_OBSERVATIONS];
    let mask = [1.0f32; N_MOVES];

    let mut initial_loss = LossMetrics {
        policy_loss: 0.0,
        value_loss: 0.0,
        total_loss: 0.0,
    };
    let mut final_loss = initial_loss;

    for step in 0..config.steps {
        grads.zero_out();
        let mut p_sum = 0.0f32;
        let mut v_sum = 0.0f32;
        let mut t_sum = 0.0f32;

        // Progressive curriculum: unlock deeper scrambles over training
        let progress = (step + 1) as f32 / config.steps.max(1) as f32;
        let current_max_depth =
            (((progress * config.max_depth as f32).ceil() as usize).max(1)).min(config.max_depth);

        for _ in 0..config.batch_size {
            let depth = 1 + rng.gen_range(current_max_depth);
            let (cube, target_move) = sample_curriculum_state(&mut rng, depth);
            cube.write_observation(&mut obs);
            let target_value = SOLVED_REWARD + (depth as f32) * STEP_PENALTY;

            let m = net.backward_sample(
                &obs,
                &mask,
                target_move.0 as usize,
                target_value,
                config.value_loss_coef,
                &mut grads,
            );
            p_sum += m.policy_loss;
            v_sum += m.value_loss;
            t_sum += m.total_loss;
        }

        let inv_bs = 1.0 / config.batch_size as f32;
        grads.scale(inv_bs);
        optimizer.step(&mut net, &grads);

        let metrics = LossMetrics {
            policy_loss: p_sum * inv_bs,
            value_loss: v_sum * inv_bs,
            total_loss: t_sum * inv_bs,
        };
        if step == 0 {
            initial_loss = metrics;
        }
        final_loss = metrics;
    }

    let summary = TrainSummary {
        initial_loss,
        final_loss,
        steps: config.steps,
    };
    (net, summary)
}

/// Evaluates greedy masked policy rollouts on seeded scrambles of `depth`.
#[must_use]
pub fn evaluate_policy(
    net: &PolicyValueNet,
    depth: usize,
    episodes: usize,
    max_steps: usize,
    seed: u64,
) -> EvalReport {
    let mut rng = Rng::new(seed);
    let mut obs = [0.0f32; N_OBSERVATIONS];
    let mut mask = [0.0f32; N_MOVES];
    let mut solved = 0usize;
    let mut total_moves = 0usize;

    for _ in 0..episodes {
        let (mut cube, _) = sample_curriculum_state(&mut rng, depth);
        let mut last: Option<Move> = None;

        for step in 1..=max_steps {
            if cube.is_solved() {
                solved += 1;
                total_moves += step - 1;
                break;
            }
            cube.write_observation(&mut obs);
            cube.write_canonical_mask(last, &mut mask);
            let mv = net.select_greedy_action(&obs, &mask);
            cube.apply(mv);
            last = Some(mv);
            if cube.is_solved() {
                solved += 1;
                total_moves += step;
                break;
            }
        }
    }

    EvalReport {
        episodes,
        solved,
        solve_rate: solved as f32 / episodes.max(1) as f32,
        mean_solved_moves: if solved > 0 {
            total_moves as f32 / solved as f32
        } else {
            0.0
        },
    }
}

/// Evaluates a deterministic masked random walk baseline on the same scrambles.
#[must_use]
pub fn evaluate_random_baseline(
    depth: usize,
    episodes: usize,
    max_steps: usize,
    seed: u64,
) -> EvalReport {
    let mut rng = Rng::new(seed);
    let mut walk_rng = Rng::new(seed.wrapping_add(0x55aa));
    let mut mask = [0.0f32; N_MOVES];
    let mut solved = 0usize;
    let mut total_moves = 0usize;

    for _ in 0..episodes {
        let (mut cube, _) = sample_curriculum_state(&mut rng, depth);
        let mut last: Option<Move> = None;

        for step in 1..=max_steps {
            cube.write_canonical_mask(last, &mut mask);
            let legal: Vec<usize> = (0..N_MOVES).filter(|&i| mask[i] > 0.0).collect();
            let mv = Move::from_index(legal[walk_rng.gen_range(legal.len())] as u8)
                .expect("action in 0..18");
            cube.apply(mv);
            last = Some(mv);
            if cube.is_solved() {
                solved += 1;
                total_moves += step;
                break;
            }
        }
    }

    EvalReport {
        episodes,
        solved,
        solve_rate: solved as f32 / episodes.max(1) as f32,
        mean_solved_moves: if solved > 0 {
            total_moves as f32 / solved as f32
        } else {
            0.0
        },
    }
}

/// Saves a [`PolicyValueNet`] checkpoint with provenance metadata as compact JSON.
///
/// # Errors
///
/// Returns an `std::io::Error` if the file cannot be written.
pub fn save_checkpoint(
    net: &PolicyValueNet,
    config: &TrainConfig,
    summary: &TrainSummary,
    path: &Path,
) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let fmt_slice = |xs: &[f32]| -> String {
        let mut s = String::with_capacity(xs.len() * 8 + 2);
        s.push('[');
        for (i, &x) in xs.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            // Compact 5-decimal formatting keeps the committed checkpoint small.
            s.push_str(&format!("{x:.5}"));
        }
        s.push(']');
        s
    };

    let json = format!(
        "{{\n  \"format\": \"color-cube-policy-v1\",\n  \"seed\": {},\n  \"hidden_dim\": {},\n  \"max_depth\": {},\n  \"steps\": {},\n  \"final_total_loss\": {:.5},\n  \"w1\": {},\n  \"b1\": {},\n  \"w_policy\": {},\n  \"b_policy\": {},\n  \"w_value\": {},\n  \"b_value\": {:.5}\n}}\n",
        config.seed,
        net.hidden_dim,
        config.max_depth,
        summary.steps,
        summary.final_loss.total_loss,
        fmt_slice(&net.w1),
        fmt_slice(&net.b1),
        fmt_slice(&net.w_policy),
        fmt_slice(&net.b_policy),
        fmt_slice(&net.w_value),
        net.b_value,
    );

    fs::write(path, json)
}

/// Loads a [`PolicyValueNet`] checkpoint previously written by [`save_checkpoint`].
///
/// # Errors
///
/// Returns an `std::io::Error` if the file cannot be read or parsed.
pub fn load_checkpoint(path: &Path) -> std::io::Result<PolicyValueNet> {
    let text = fs::read_to_string(path)?;
    let hidden_dim = parse_usize_field(&text, "hidden_dim")?;
    let w1 = parse_f32_array(&text, "w1")?;
    let b1 = parse_f32_array(&text, "b1")?;
    let w_policy = parse_f32_array(&text, "w_policy")?;
    let b_policy_vec = parse_f32_array(&text, "b_policy")?;
    let w_value = parse_f32_array(&text, "w_value")?;
    let b_value = parse_f32_field(&text, "b_value")?;

    if w1.len() != hidden_dim * N_OBSERVATIONS
        || b1.len() != hidden_dim
        || w_policy.len() != N_MOVES * hidden_dim
        || b_policy_vec.len() != N_MOVES
        || w_value.len() != hidden_dim
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "checkpoint tensor dimensions do not match hidden_dim",
        ));
    }

    let mut b_policy = [0.0f32; N_MOVES];
    b_policy.copy_from_slice(&b_policy_vec);

    Ok(PolicyValueNet {
        hidden_dim,
        w1,
        b1,
        w_policy,
        b_policy,
        w_value,
        b_value,
    })
}

fn find_field_value<'a>(text: &'a str, key: &str) -> std::io::Result<&'a str> {
    let needle = format!("\"{key}\":");
    let idx = text.find(&needle).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("missing field {key}"),
        )
    })?;
    Ok(text[idx + needle.len()..].trim_start())
}

fn parse_usize_field(text: &str, key: &str) -> std::io::Result<usize> {
    let rest = find_field_value(text, key)?;
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    rest[..end]
        .parse::<usize>()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, format!("{key}: {e}")))
}

fn parse_f32_field(text: &str, key: &str) -> std::io::Result<f32> {
    let rest = find_field_value(text, key)?;
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E')))
        .unwrap_or(rest.len());
    rest[..end]
        .parse::<f32>()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, format!("{key}: {e}")))
}

fn parse_f32_array(text: &str, key: &str) -> std::io::Result<Vec<f32>> {
    let rest = find_field_value(text, key)?;
    if !rest.starts_with('[') {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("expected array for {key}"),
        ));
    }
    let close = rest.find(']').ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("unterminated array for {key}"),
        )
    })?;
    let body = &rest[1..close];
    body.split(',')
        .map(|tok| {
            tok.trim().parse::<f32>().map_err(|e| {
                std::io::Error::new(std::io::ErrorKind::InvalidData, format!("{key}: {e}"))
            })
        })
        .collect()
}
