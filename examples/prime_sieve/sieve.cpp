#include <iostream>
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
