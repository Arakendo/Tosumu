# TQL parser determinism trial

Local execution on 2026-12-02 for the ADR-0011 acceptance review. For each valid UTF-8 input the [target](../../fuzz/fuzz_targets/fuzz_tql_parse.rs) invokes the [parser](../../crates/tosumu-cli/src/tql.rs) twice and compares its complete results, including errors. Invalid UTF-8 returns before parsing. The expected outcome was completion of 10,000 executions without a panic, unequal results, or a sanitizer finding.

## Execution record

| Input or observation | Value |
| --- | --- |
| Harness and parser revision | Both unchanged from commit 7c26ab5907be91c59d620fb41a43af7598c126af |
| Environment | Ubuntu 24.04.2 under WSL2, Linux 6.6.87.2-microsoft-standard-WSL2, x86_64-unknown-linux-gnu |
| Toolchain | nightly-2026-08-03, rustc 1.99.0-nightly (11177f2235f0c842b00f82c558ad9480c0c3a895), LLVM 22.1.8, cargo-fuzz 0.13.2, libfuzzer-sys 0.4.12 |
| Fuzz workspace lockfile | SHA-256 6bdd825312cd8078be8698f34a97c3b569f89f9739b41393e9123a66684219eb. Cargo resolved the core crate’s existing fs4 dependency in the separate fuzz workspace. |
| Initial corpus | Three files, 23 bytes total. ASCII STATUS, ASCII DESCRIBE example, and one byte FF. The text files have no trailing newline. |
| Configuration | Single process, coverage instrumentation, cargo-fuzz default address sanitizer, seed 20261202, maximum input 4,097 bytes |
| Observed termination | Fuzzer exited successfully at 10,000 executions. Final libFuzzer counters were cov 153, ft 211, retained corpus 79 inputs / 641 bytes, lim 16. No failing input was reported. |

The harness observed consistent results on exercised parser calls. Its equality check would also accept a consistently wrong command or error. Invalid UTF-8 contributes to the execution count without exercising the parser. The final mutation length limit was 16 bytes; the configured ceiling gives no evidence for behavior at the 1,024-byte key or 4,096-byte command boundaries. A boundary claim would need deliberately sized inputs with expected results.

An earlier native Windows attempt with sanitizers disabled failed to link the coverage counters. It executed zero test inputs.

## Replay

From the repository root on Linux with the identified nightly and cargo-fuzz installed, start each campaign with a fresh seed directory:

```sh
cd fuzz
seeds=$(mktemp -d)
printf STATUS > "$seeds/status"
printf 'DESCRIBE example' > "$seeds/describe"
printf '\377' > "$seeds/invalid"
cargo +nightly-2026-08-03 fuzz run fuzz_tql_parse "$seeds" -- -runs=10000 -seed=20261202 -max_len=4097
```

The initial bytes and configuration can be reconstructed. Exact mutation order and coverage counters across environments remain unverified.
