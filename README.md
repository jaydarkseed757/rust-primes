# rust-primes

A fast, parallel prime number sieve written in Rust.

## How it works

Uses a **segmented Sieve of Eratosthenes** with two phases:

1. **Base sieve** — finds all primes up to √N using a simple odd-number sieve
2. **Segmented sieve** — divides the remaining range into fixed-size segments (tuned to fit in L1 cache at ~32KB each) and sieves them in parallel using [Rayon](https://github.com/rayon-rs/rayon)

This approach keeps memory usage low regardless of N, since only one segment needs to be in cache at a time, while Rayon automatically distributes segments across all CPU cores.

## Usage

```
cargo build --release
./target/release/primes -n <limit> [-p]
```

| Flag | Description |
|------|-------------|
| `-n <limit>` | Find all primes up to this number (required) |
| `-p` | Print the full list of primes |

## Example

```
$ ./target/release/primes -n 1000000000
Count:    50847534
Memory:   388.26 MB result  |  396.22 MB peak RSS
Time:     2.341ms wall  |  18.203ms cpu (user 18.012ms  sys 0.191ms)
CPU:      97.3% utilization across 8 threads
```

## Dependencies

- [`rayon`](https://crates.io/crates/rayon) — data parallelism
- [`libc`](https://crates.io/crates/libc) — CPU time and peak RSS via `getrusage`
