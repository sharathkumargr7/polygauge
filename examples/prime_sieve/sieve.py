n = 1_000_000
is_prime = bytearray([1]) * (n + 1)
is_prime[0] = is_prime[1] = 0
i = 2
while i * i <= n:
    if is_prime[i]:
        is_prime[i * i : n + 1 : i] = bytearray(len(range(i * i, n + 1, i)))
    i += 1
print(f"Primes up to {n}: {sum(is_prime)}")
