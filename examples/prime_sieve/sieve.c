#include <stdio.h>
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
