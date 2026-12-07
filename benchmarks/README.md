# LZ80N benchmarks on the Agon

`benchmark.lz80n` runs seven typical tasks and shows how long one run of
each takes, timed with the 60 Hz frame counter:

| Task | Work |
|------|------|
| loop | empty `for` loop, 10 000 iterations |
| arith | `s = (s + i * 7) % 1000`, 5 000 iterations |
| sieve | primes below 2000 (sieve of Eratosthenes) |
| print | `"LZ80N speed test"` at a fixed position, 500 times |
| string | build a 50-character string one character at a time, 20 times |
| sqrt | sum of `sqrt(i)`, i = 1 .. 1000 |
| plot | 128 × 64 pixels |

The program prints a check line at the end:
`arith 500  primes 303  sqrt 20615`.

## Running

* **On the Agon**: `lz80nc benchmarks/benchmark.lz80n`, copy
  `benchmark.bin` to the SD card, then `load benchmark.bin` and `run`.
  Each task runs 10 times and the time of one run is shown.
* **In the built-in emulator** (from `compiler/`):
  `cargo test --release ez80_benchmark_program -- --ignored --nocapture`.

## Results (built-in emulator)

The compiler's Agon emulator (`compiler/src/agon_emu.rs`) counts one cycle
per byte fetched or moved at 18.432 MHz and answers VDP commands at once, so
`print` and `plot` (VDU commands to the VDP) are faster there than on a real
machine, where the serial link to the VDP sets their pace.

| Task | Time of one run |
|------|----------------:|
| loop | 10 ms |
| arith | 51 ms |
| sieve | 21 ms |
| print | 38 ms |
| string | 13 ms |
| sqrt | 11 ms |
| plot | 75 ms |

## Cycle counts of typical work

`cargo test --release ez80_bench -- --ignored --nocapture` runs nine small
programs in the emulator and prints their cycle counts (loops, arrays,
calls, recursion, strings, `long`, `fixed`, `far` arrays, structs), and
`ez80_bench_selfhost` the stages of the self-hosted compiler. These are the
yardstick of the speed work on the compiler.
