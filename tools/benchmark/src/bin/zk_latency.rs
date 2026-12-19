//! Latency of on-chain ZK proof verification against the 100 ms target in
//! PRD section 15, measured on release Wasm in the Soroban test host.
//!
//! ```text
//! stellar contract build --package zk-verifier
//! stellar contract build --package compliance
//! cargo run --release -p stellarforge-benchmark --bin zk_latency
//! ```
//!
//! Exits with a failure when any operation's p99 reaches the target. Set
//! `ZK_BENCH_ITERATIONS` to change the sample count (default 1000),
//! `ZK_BENCH_WASM_DIR` to read the Wasm from elsewhere, and
//! `ZK_BENCH_BREAKDOWN=1` to print the host's cost breakdown of one
//! `verify_proof` call instead.
//!
//! The proofs are made with the verifier's forgeable test key. A Groth16
//! verification does the same host work for any well-formed key: one
//! multi-scalar multiplication over the public inputs and a four-pair pairing.

use std::{env, fs, path::PathBuf, process::ExitCode, time::Instant};

use soroban_sdk::{
    testutils::{Address as _, EnvTestConfig, Ledger},
    Address, BytesN, Env, Vec as SorobanVec,
};

use compliance::ComplianceContractClient;
use zk_verifier::{
    testutils::{prove, public_inputs, verifying_key},
    ZkVerifierContractClient,
};

/// PRD section 15: "ZK proof verified on-chain in < 100ms simulated latency".
const TARGET_MS: f64 = 100.0;
const DEFAULT_ITERATIONS: u32 = 1_000;
/// Discarded leading calls, so one-off process start-up work is not sampled.
const WARMUP: u32 = 20;
const NOW: u32 = 1_000;

type Proof = (BytesN<256>, SorobanVec<BytesN<32>>);

struct Sample {
    operation: &'static str,
    millis: Vec<f64>,
    instructions: i64,
    mem_bytes: i64,
}

/// Nearest-rank percentile of an ascending, non-empty slice.
fn percentile(sorted: &[f64], p: f64) -> f64 {
    let rank = (p / 100.0 * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

/// Times `call` over `iterations` inputs that `prepare` builds off the clock.
fn sample<T>(
    env: &Env,
    operation: &'static str,
    iterations: u32,
    mut prepare: impl FnMut(u32) -> T,
    mut call: impl FnMut(T),
) -> Sample {
    let mut millis = Vec::with_capacity(iterations as usize);
    for i in 0..WARMUP + iterations {
        let input = prepare(i);
        let start = Instant::now();
        call(input);
        let elapsed = start.elapsed();
        if i >= WARMUP {
            millis.push(elapsed.as_secs_f64() * 1_000.0);
        }
    }
    let resources = env.cost_estimate().resources();
    millis.sort_by(f64::total_cmp);
    Sample {
        operation,
        millis,
        instructions: resources.instructions,
        mem_bytes: resources.mem_bytes,
    }
}

struct Deployment<'a> {
    env: Env,
    subject: Address,
    verifier: ZkVerifierContractClient<'a>,
    compliance: ComplianceContractClient<'a>,
}

impl Deployment<'_> {
    /// Registers the release Wasm of both contracts and wires them together.
    fn new(wasm_dir: &std::path::Path) -> Result<Self, String> {
        let read = |name: &str| {
            let path = wasm_dir.join(name);
            fs::read(&path).map_err(|e| {
                format!(
                    "{}: {e}. Build it with `stellar contract build`.",
                    path.display()
                )
            })
        };
        let verifier_wasm = read("zk_verifier.wasm")?;
        let compliance_wasm = read("compliance.wasm")?;

        let env = Env::new_with_config(EnvTestConfig {
            capture_snapshot_at_drop: false,
        });
        // Registering Wasm runs the constructor below the test root, so its
        // admin authorization is not a root one.
        env.mock_all_auths_allowing_non_root_auth();
        env.ledger().with_mut(|l| l.sequence_number = NOW);

        let admin = Address::generate(&env);
        let subject = Address::generate(&env);
        let verifier_id = env.register(verifier_wasm.as_slice(), (&admin, &verifying_key(&env)));
        let compliance_id = env.register(compliance_wasm.as_slice(), (&admin,));
        let verifier = ZkVerifierContractClient::new(&env, &verifier_id);
        let compliance = ComplianceContractClient::new(&env, &compliance_id);
        compliance.set_zk_verifier(&verifier_id);
        verifier.set_consumer(&compliance_id, &true);
        verifier.set_consumer(&admin, &true);

        Ok(Self {
            env,
            subject,
            verifier,
            compliance,
        })
    }

    /// A proof for the subject with a nullifier unique to `nullifier`.
    fn proof(&self, nullifier: u32) -> Proof {
        let inputs = public_inputs(&self.env, nullifier, 2, NOW - 10, NOW + 100, &self.subject);
        (prove(&self.env, &inputs), inputs)
    }
}

fn run() -> Result<bool, String> {
    let iterations = match env::var("ZK_BENCH_ITERATIONS") {
        Ok(v) => v
            .parse::<u32>()
            .ok()
            .filter(|n| *n > 0)
            .ok_or("ZK_BENCH_ITERATIONS must be a positive integer")?,
        Err(_) => DEFAULT_ITERATIONS,
    };
    let wasm_dir = env::var_os("ZK_BENCH_WASM_DIR").map_or_else(
        || {
            let target = env::var_os("CARGO_TARGET_DIR").map_or_else(
                || PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target")),
                PathBuf::from,
            );
            target.join("wasm32v1-none/release")
        },
        PathBuf::from,
    );

    let d = Deployment::new(&wasm_dir)?;
    let consumer = d.verifier.admin();

    if env::var_os("ZK_BENCH_BREAKDOWN").is_some() {
        let (proof, inputs) = d.proof(1);
        assert!(d.verifier.verify_proof(&proof, &inputs));
        d.env.cost_estimate().budget().print();
        return Ok(true);
    }

    // Each consuming operation needs nullifiers nothing else has spent.
    let samples = [
        sample(
            &d.env,
            "zk-verifier verify_proof",
            iterations,
            |i| d.proof(i),
            |(proof, inputs)| assert!(d.verifier.verify_proof(&proof, &inputs)),
        ),
        sample(
            &d.env,
            "zk-verifier verify_and_consume",
            iterations,
            |i| d.proof(1_000_000 + i),
            |(proof, inputs)| {
                d.verifier
                    .verify_and_consume(&consumer, &d.subject, &proof, &inputs);
            },
        ),
        sample(
            &d.env,
            "compliance submit_zk_proof",
            iterations,
            |i| d.proof(2_000_000 + i),
            |(proof, inputs)| d.compliance.submit_zk_proof(&d.subject, &proof, &inputs),
        ),
        sample(
            &d.env,
            "compliance is_compliant_zk",
            iterations,
            |_| (),
            |()| assert!(d.compliance.is_compliant_zk(&d.subject, &2)),
        ),
    ];

    println!("Iterations per operation: {iterations} (after {WARMUP} warm-up calls)\n");
    println!("| Operation | p50 ms | p90 ms | p95 ms | p99 ms | max ms | CPU instructions | Memory bytes |");
    println!("|---|---:|---:|---:|---:|---:|---:|---:|");
    let mut within = true;
    for s in &samples {
        let p99 = percentile(&s.millis, 99.0);
        within &= p99 < TARGET_MS;
        println!(
            "| `{}` | {:.2} | {:.2} | {:.2} | {:.2} | {:.2} | {} | {} |",
            s.operation,
            percentile(&s.millis, 50.0),
            percentile(&s.millis, 90.0),
            percentile(&s.millis, 95.0),
            p99,
            percentile(&s.millis, 100.0),
            s.instructions,
            s.mem_bytes,
        );
    }
    println!(
        "\n{}: p99 {} the {TARGET_MS} ms target",
        if within { "PASS" } else { "FAIL" },
        if within { "is under" } else { "reaches" },
    );
    Ok(within)
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(message) => {
            eprintln!("zk_latency: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::percentile;

    #[test]
    fn percentile_uses_the_nearest_rank() {
        let samples: Vec<f64> = (1..=200).map(f64::from).collect();
        assert_eq!(percentile(&samples, 50.0), 100.0);
        assert_eq!(percentile(&samples, 99.0), 198.0);
        assert_eq!(percentile(&samples, 100.0), 200.0);
    }

    #[test]
    fn percentile_of_one_sample_is_that_sample() {
        assert_eq!(percentile(&[7.0], 50.0), 7.0);
        assert_eq!(percentile(&[7.0], 99.0), 7.0);
    }
}
