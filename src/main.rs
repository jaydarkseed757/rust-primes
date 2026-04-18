use std::env;
use std::mem::size_of;
use std::process;
use std::time::Instant;
use rayon::prelude::*;

// Segment size in odd numbers — tuned to fit in L1 cache (~32KB)
const SEGMENT_SIZE: usize = 1 << 18; // 262144 odd numbers = 32KB sieve

/// Returns (user_ms, sys_ms) CPU time for the current process via getrusage.
fn cpu_time_ms() -> (f64, f64) {
    unsafe {
        let mut usage = std::mem::zeroed::<libc::rusage>();
        libc::getrusage(libc::RUSAGE_SELF, &mut usage);
        let user = usage.ru_utime.tv_sec as f64 * 1000.0
            + usage.ru_utime.tv_usec as f64 / 1000.0;
        let sys = usage.ru_stime.tv_sec as f64 * 1000.0
            + usage.ru_stime.tv_usec as f64 / 1000.0;
        (user, sys)
    }
}

/// Returns peak RSS in bytes via getrusage.
fn peak_rss_bytes() -> u64 {
    unsafe {
        let mut usage = std::mem::zeroed::<libc::rusage>();
        libc::getrusage(libc::RUSAGE_SELF, &mut usage);
        // macOS reports in bytes; Linux reports in KB
        #[cfg(target_os = "macos")]
        { usage.ru_maxrss as u64 }
        #[cfg(not(target_os = "macos"))]
        { usage.ru_maxrss as u64 * 1024 }
    }
}

fn format_bytes(bytes: u64) -> String {
    if bytes >= 1 << 20 {
        format!("{:.2} MB", bytes as f64 / (1 << 20) as f64)
    } else if bytes >= 1 << 10 {
        format!("{:.2} KB", bytes as f64 / (1 << 10) as f64)
    } else {
        format!("{} B", bytes)
    }
}

/// Simple sieve up to `limit`, returns all primes. Used for the base (sqrt) range.
fn base_sieve(limit: usize) -> Vec<usize> {
    if limit < 2 {
        return vec![];
    }
    // Sieve only odd indices: index i represents number 2*i + 1
    // (limit+1)/2 gives the exact count of odd numbers in [1, limit]
    let size = (limit + 1) / 2;
    let mut is_prime = vec![true; size];
    is_prime[0] = false; // 1 is not prime

    let mut i = 1usize;
    loop {
        let p = 2 * i + 1;
        if p * p > limit {
            break;
        }
        if is_prime[i] {
            let mut j = (p * p - 1) / 2;
            while j < size {
                is_prime[j] = false;
                j += p;
            }
        }
        i += 1;
    }

    let mut primes = vec![2usize];
    primes.extend(
        is_prime[1..]
            .iter()
            .enumerate()
            .filter_map(|(i, &p)| if p { Some(2 * (i + 1) + 1) } else { None }),
    );
    primes
}

/// Sieve one segment [low, high] (both inclusive).
/// `base_primes` must contain all primes up to sqrt(high).
fn sieve_segment(low: usize, high: usize, base_primes: &[usize]) -> Vec<usize> {
    let low_odd = if low % 2 == 0 { low + 1 } else { low };
    if low_odd > high {
        return vec![];
    }

    let count = (high - low_odd) / 2 + 1;
    let mut sieve = vec![true; count];

    for &p in base_primes {
        if p == 2 {
            continue;
        }
        if p * p > high {
            break;
        }
        let rem = low_odd % p;
        let candidate = if rem == 0 { low_odd } else { low_odd + (p - rem) };
        let start = if candidate % 2 == 0 { candidate + p } else { candidate };
        if start > high {
            continue;
        }
        let mut j = start;
        while j <= high {
            sieve[(j - low_odd) / 2] = false;
            j += 2 * p;
        }
    }

    sieve
        .iter()
        .enumerate()
        .filter_map(|(i, &prime)| if prime { Some(low_odd + 2 * i) } else { None })
        .collect()
}

fn find_primes(limit: usize) -> Vec<usize> {
    if limit < 2 {
        return vec![];
    }
    if limit == 2 {
        return vec![2];
    }

    let sqrt_limit = (limit as f64).sqrt() as usize + 1;
    let base_primes = base_sieve(sqrt_limit.min(limit));

    if sqrt_limit >= limit {
        return base_primes.into_iter().filter(|&p| p <= limit).collect();
    }

    let seg_start = sqrt_limit + 1;
    let segments: Vec<(usize, usize)> = (0..)
        .map(|i| {
            let low = seg_start + i * SEGMENT_SIZE * 2;
            let high = (low + SEGMENT_SIZE * 2 - 1).min(limit);
            (low, high)
        })
        .take_while(|&(low, _)| low <= limit)
        .collect();

    let segment_results: Vec<Vec<usize>> = segments
        .par_iter()
        .map(|&(low, high)| sieve_segment(low, high, &base_primes))
        .collect();

    let mut primes: Vec<usize> = base_primes.into_iter().filter(|&p| p <= limit).collect();
    for seg in segment_results {
        primes.extend(seg);
    }
    primes
}

fn main() {
    let args: Vec<String> = env::args().collect();

    let mut limit: Option<usize> = None;
    let mut print_primes = false;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "-n" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("Error: -n requires a value");
                    process::exit(1);
                }
                match args[i].parse::<usize>() {
                    Ok(n) => limit = Some(n),
                    Err(_) => {
                        eprintln!("Error: '{}' is not a valid positive integer", args[i]);
                        process::exit(1);
                    }
                }
            }
            "-p" => print_primes = true,
            _ => {
                eprintln!("Unknown argument: {}", args[i]);
                eprintln!("Usage: primes -n <limit> [-p]");
                process::exit(1);
            }
        }
        i += 1;
    }

    let limit = match limit {
        Some(n) => n,
        None => {
            eprintln!("Usage: primes -n <limit> [-p]");
            process::exit(1);
        }
    };

    let (cpu_user_before, cpu_sys_before) = cpu_time_ms();
    let wall_start = Instant::now();

    let primes = find_primes(limit);

    let wall_ms = wall_start.elapsed().as_secs_f64() * 1000.0;
    let (cpu_user_after, cpu_sys_after) = cpu_time_ms();

    let cpu_user_ms = cpu_user_after - cpu_user_before;
    let cpu_sys_ms  = cpu_sys_after  - cpu_sys_before;
    let cpu_total_ms = cpu_user_ms + cpu_sys_ms;

    let result_mem = primes.len() * size_of::<usize>();
    let peak_rss   = peak_rss_bytes();
    let threads    = rayon::current_num_threads();
    let cpu_util   = if wall_ms > 0.0 {
        cpu_total_ms / (wall_ms * threads as f64) * 100.0
    } else {
        0.0
    };

    if print_primes {
        println!("{:?}", primes);
    }

    println!("Count:    {}", primes.len());
    println!("Memory:   {} result  |  {} peak RSS", format_bytes(result_mem as u64), format_bytes(peak_rss));
    println!("Time:     {:.3}ms wall  |  {:.3}ms cpu (user {:.3}ms  sys {:.3}ms)", wall_ms, cpu_total_ms, cpu_user_ms, cpu_sys_ms);
    println!("CPU:      {:.1}% utilization across {} threads", cpu_util, threads);
}
