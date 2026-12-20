use crate::json::{self, JsonValue};
use crate::runner::SuiteResult;
use std::fs;
use std::path::PathBuf;

pub fn history_file_path() -> PathBuf {
    PathBuf::from("polygauge_history.json")
}

pub fn load_history() -> Vec<JsonValue> {
    let path = history_file_path();
    let raw = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    match json::parse(&raw) {
        Ok(JsonValue::Array(arr)) => arr,
        _ => Vec::new(),
    }
}

pub fn save_to_history(suite: &SuiteResult) {
    let mut history = load_history();
    history.insert(0, suite.to_json());
    if history.len() > 30 {
        history.truncate(30);
    }
    let val = JsonValue::Array(history);
    let _ = fs::write(history_file_path(), val.to_json_pretty());
}

pub fn clear_history() -> Result<(), String> {
    let path = history_file_path();
    if path.exists() {
        fs::remove_file(&path).map_err(|e| format!("Failed to clear history: {}", e))?;
    }
    Ok(())
}

fn preset_item(lang_id: &str, code: &str) -> JsonValue {
    let mut map = JsonValue::obj();
    map.insert("lang_id".to_string(), JsonValue::from_str(lang_id));
    map.insert("code".to_string(), JsonValue::from_str(code));
    JsonValue::Object(map)
}

fn preset(id: &str, name: &str, description: &str, targets: Vec<JsonValue>) -> JsonValue {
    let mut map = JsonValue::obj();
    map.insert("id".to_string(), JsonValue::from_str(id));
    map.insert("name".to_string(), JsonValue::from_str(name));
    map.insert("description".to_string(), JsonValue::from_str(description));
    map.insert("targets".to_string(), JsonValue::Array(targets));
    JsonValue::Object(map)
}

pub fn builtin_presets_json() -> JsonValue {
    let sieve = preset(
        "prime_sieve",
        "Prime Sieve (1,000,000)",
        "Sieve of Eratosthenes up to 1M — tests tight loops & linear array memory bandwidth.",
        vec![
            preset_item(
                "c",
                r#"#include <stdio.h>
#include <stdlib.h>

int main(void) {
    const int N = 1000000;
    char *is_prime = (char *)malloc(N + 1);
    for (int i = 0; i <= N; i++) is_prime[i] = 1;
    is_prime[0] = is_prime[1] = 0;
    for (int i = 2; i * i <= N; i++) {
        if (is_prime[i]) {
            for (int j = i * i; j <= N; j += i) is_prime[j] = 0;
        }
    }
    int count = 0;
    for (int i = 2; i <= N; i++) if (is_prime[i]) count++;
    printf("Primes up to %d: %d\n", N, count);
    free(is_prime);
    return 0;
}
"#,
            ),
            preset_item(
                "cpp",
                r#"#include <iostream>
#include <vector>

int main() {
    const int N = 1000000;
    std::vector<char> is_prime(N + 1, 1);
    is_prime[0] = is_prime[1] = 0;
    for (int i = 2; i * i <= N; ++i) {
        if (is_prime[i]) {
            for (int j = i * i; j <= N; j += i) is_prime[j] = 0;
        }
    }
    int count = 0;
    for (int i = 2; i <= N; ++i) if (is_prime[i]) ++count;
    std::cout << "Primes up to " << N << ": " << count << "\n";
    return 0;
}
"#,
            ),
            preset_item(
                "rust",
                r#"fn main() {
    let n: usize = 1_000_000;
    let mut is_prime = vec![true; n + 1];
    is_prime[0] = false;
    is_prime[1] = false;
    let mut i = 2;
    while i * i <= n {
        if is_prime[i] {
            let mut j = i * i;
            while j <= n {
                is_prime[j] = false;
                j += i;
            }
        }
        i += 1;
    }
    let count = is_prime.iter().filter(|&&p| p).count();
    println!("Primes up to {}: {}", n, count);
}
"#,
            ),
            preset_item(
                "zig",
                r#"const std = @import("std");

pub fn main(init: std.process.Init) !void {
    const n: usize = 1_000_000;
    const is_prime = try std.heap.page_allocator.alloc(bool, n + 1);
    defer std.heap.page_allocator.free(is_prime);
    @memset(is_prime, true);
    is_prime[0] = false;
    is_prime[1] = false;
    var i: usize = 2;
    while (i * i <= n) : (i += 1) {
        if (is_prime[i]) {
            var j: usize = i * i;
            while (j <= n) : (j += i) is_prime[j] = false;
        }
    }
    var count: usize = 0;
    for (is_prime) |p| if (p) { count += 1; };
    var buf: [64]u8 = undefined;
    var stdout = std.Io.File.stdout().writer(init.io, &buf);
    try stdout.interface.print("Primes up to {d}: {d}\n", .{ n, count });
    try stdout.interface.flush();
}
"#,
            ),
            preset_item(
                "go",
                r#"package main

import "fmt"

func main() {
	const n = 1000000
	isPrime := make([]bool, n+1)
	for i := 2; i <= n; i++ {
		isPrime[i] = true
	}
	for i := 2; i*i <= n; i++ {
		if isPrime[i] {
			for j := i * i; j <= n; j += i {
				isPrime[j] = false
			}
		}
	}
	count := 0
	for i := 2; i <= n; i++ {
		if isPrime[i] {
			count++
		}
	}
	fmt.Printf("Primes up to %d: %d\n", n, count)
}
"#,
            ),
            preset_item(
                "java",
                r#"import java.util.Arrays;

public class Main {
    public static void main(String[] args) {
        int n = 1_000_000;
        boolean[] isPrime = new boolean[n + 1];
        Arrays.fill(isPrime, true);
        isPrime[0] = isPrime[1] = false;
        for (int i = 2; i * i <= n; i++) {
            if (isPrime[i]) {
                for (int j = i * i; j <= n; j += i) isPrime[j] = false;
            }
        }
        int count = 0;
        for (int i = 2; i <= n; i++) if (isPrime[i]) count++;
        System.out.println("Primes up to " + n + ": " + count);
    }
}
"#,
            ),
            preset_item(
                "typescript",
                r#"const N: number = 1_000_000;
const isPrime = new Uint8Array(N + 1);
isPrime.fill(1);
isPrime[0] = isPrime[1] = 0;
for (let i = 2; i * i <= N; i++) {
  if (isPrime[i]) {
    for (let j = i * i; j <= N; j += i) isPrime[j] = 0;
  }
}
let count = 0;
for (let i = 2; i <= N; i++) if (isPrime[i]) count++;
console.log(`Primes up to ${N}: ${count}`);
"#,
            ),
            preset_item(
                "javascript",
                r#"const N = 1_000_000;
const isPrime = new Uint8Array(N + 1);
isPrime.fill(1);
isPrime[0] = isPrime[1] = 0;
for (let i = 2; i * i <= N; i++) {
  if (isPrime[i]) {
    for (let j = i * i; j <= N; j += i) isPrime[j] = 0;
  }
}
let count = 0;
for (let i = 2; i <= N; i++) if (isPrime[i]) count++;
console.log(`Primes up to ${N}: ${count}`);
"#,
            ),
            preset_item(
                "python",
                r#"n = 1_000_000
is_prime = bytearray([1]) * (n + 1)
is_prime[0] = is_prime[1] = 0
i = 2
while i * i <= n:
    if is_prime[i]:
        is_prime[i * i : n + 1 : i] = bytearray(len(range(i * i, n + 1, i)))
    i += 1
print(f"Primes up to {n}: {sum(is_prime)}")
"#,
            ),
        ],
    );

    let fib = preset(
        "fibonacci",
        "Recursive Fibonacci (36)",
        "Naive recursive fib(36) — stresses function call overhead, stack frames, and JIT/AOT optimizations.",
        vec![
            preset_item(
                "c",
                r#"#include <stdio.h>

long long fib(int n) {
    if (n <= 1) return n;
    return fib(n - 1) + fib(n - 2);
}

int main(void) {
    printf("fib(36) = %lld\n", fib(36));
    return 0;
}
"#,
            ),
            preset_item(
                "rust",
                r#"fn fib(n: u64) -> u64 {
    if n <= 1 {
        return n;
    }
    fib(n - 1) + fib(n - 2)
}

fn main() {
    println!("fib(36) = {}", fib(36));
}
"#,
            ),
            preset_item(
                "go",
                r#"package main

import "fmt"

func fib(n int) int {
	if n <= 1 {
		return n
	}
	return fib(n-1) + fib(n-2)
}

func main() {
	fmt.Printf("fib(36) = %d\n", fib(36))
}
"#,
            ),
            preset_item(
                "javascript",
                r#"function fib(n) {
  if (n <= 1) return n;
  return fib(n - 1) + fib(n - 2);
}
console.log(`fib(36) = ${fib(36)}`);
"#,
            ),
            preset_item(
                "python",
                r#"def fib(n: int) -> int:
    if n <= 1:
        return n
    return fib(n - 1) + fib(n - 2)

print(f"fib(36) = {fib(36)}")
"#,
            ),
        ],
    );

    let mem_sort = preset(
        "memory_sort",
        "Memory Allocation & Sort (500K ints)",
        "Allocates 500,000 pseudo-random integers on the heap and sorts them — highlights peak RSS and memory layout.",
        vec![
            preset_item(
                "cpp",
                r#"#include <algorithm>
#include <cstdint>
#include <iostream>
#include <vector>

int main() {
    const size_t N = 500000;
    std::vector<uint32_t> data(N);
    uint32_t x = 123456789;
    for (size_t i = 0; i < N; ++i) {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        data[i] = x;
    }
    std::sort(data.begin(), data.end());
    std::cout << "Sorted " << N << " ints. First=" << data.front() << " Last=" << data.back() << "\n";
    return 0;
}
"#,
            ),
            preset_item(
                "rust",
                r#"fn main() {
    let n = 500_000usize;
    let mut data = Vec::with_capacity(n);
    let mut x: u32 = 123456789;
    for _ in 0..n {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        data.push(x);
    }
    data.sort_unstable();
    println!("Sorted {} ints. First={} Last={}", n, data[0], data[n - 1]);
}
"#,
            ),
            preset_item(
                "go",
                r#"package main

import (
	"fmt"
	"sort"
)

func main() {
	const n = 500000
	data := make([]uint32, n)
	var x uint32 = 123456789
	for i := 0; i < n; i++ {
		x ^= x << 13
		x ^= x >> 17
		x ^= x << 5
		data[i] = x
	}
	sort.Slice(data, func(i, j int) bool { return data[i] < data[j] })
	fmt.Printf("Sorted %d ints. First=%d Last=%d\n", n, data[0], data[n-1])
}
"#,
            ),
            preset_item(
                "javascript",
                r#"const N = 500_000;
const data = new Uint32Array(N);
let x = 123456789 >>> 0;
for (let i = 0; i < N; i++) {
  x ^= (x << 13) >>> 0;
  x ^= x >>> 17;
  x ^= (x << 5) >>> 0;
  data[i] = x >>> 0;
}
data.sort();
console.log(`Sorted ${N} ints. First=${data[0]} Last=${data[N - 1]}`);
"#,
            ),
            preset_item(
                "python",
                r#"N = 500_000
x = 123456789
data = [0] * N
for i in range(N):
    x ^= (x << 13) & 0xFFFFFFFF
    x ^= (x >> 17) & 0xFFFFFFFF
    x ^= (x << 5) & 0xFFFFFFFF
    data[i] = x
data.sort()
print(f"Sorted {N} ints. First={data[0]} Last={data[-1]}")
"#,
            ),
        ],
    );

    let alloc_stress = preset(
        "memory_alloc",
        "Memory Footprint Stress (40 MB Buffer)",
        "Allocates and touches 40 MB of RAM to visualize live memory curves and peak working set across runtimes.",
        vec![
            preset_item(
                "c",
                r#"#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>

int main(void) {
    const size_t MB = 40;
    const size_t N = MB * 1024 * 1024;
    uint8_t *buf = (uint8_t *)malloc(N);
    uint64_t sum = 0;
    for (size_t i = 0; i < N; i += 4096) {
        buf[i] = (uint8_t)(i & 0xFF);
        sum += buf[i];
    }
    printf("Touched %zu MB, checksum=%llu\n", MB, (unsigned long long)sum);
    free(buf);
    return 0;
}
"#,
            ),
            preset_item(
                "rust",
                r#"fn main() {
    let mb = 40usize;
    let n = mb * 1024 * 1024;
    let mut buf = vec![0u8; n];
    let mut sum: u64 = 0;
    let mut i = 0;
    while i < n {
        buf[i] = (i & 0xFF) as u8;
        sum += buf[i] as u64;
        i += 4096;
    }
    println!("Touched {} MB, checksum={}", mb, sum);
}
"#,
            ),
            preset_item(
                "javascript",
                r#"const MB = 40;
const N = MB * 1024 * 1024;
const buf = new Uint8Array(N);
let sum = 0;
for (let i = 0; i < N; i += 4096) {
  buf[i] = i & 0xff;
  sum += buf[i];
}
console.log(`Touched ${MB} MB, checksum=${sum}`);
"#,
            ),
            preset_item(
                "python",
                r#"MB = 40
N = MB * 1024 * 1024
buf = bytearray(N)
total = 0
for i in range(0, N, 4096):
    buf[i] = i & 0xFF
    total += buf[i]
print(f"Touched {MB} MB, checksum={total}")
"#,
            ),
        ],
    );

    JsonValue::Array(vec![sieve, fib, mem_sort, alloc_stress])
}
