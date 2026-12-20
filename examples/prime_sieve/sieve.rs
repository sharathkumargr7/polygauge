fn main() {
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
