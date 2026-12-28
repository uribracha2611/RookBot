# Rookbot

Rookbot is a UCI-compatible chess engine written in Rust, featuring NNUE-based evaluation trained entirely on self-generated data from scratch.

## Rating

Rookbot is estimated to be around **3310 Elo**, based on testing against Stash 33.0 and Stash 34.0.

### Results vs. Stash 33.0

*Time control: 8+0.08, NULL - 1t, 16 MB, UHO_Lichess_4852_v1.epd*

```text
Elo: 29.82 +/- 12.14, nElo: 42.03 +/- 17.02
LOS: 100.00 %, DrawRatio: 36.62 %, PairsRatio: 1.45
Games: 1600, Wins: 540, Losses: 403, Draws: 657, Points: 868.5 (54.28 %)
Ptnml(0-2): [31, 176, 293, 225, 75], WL/DD Ratio: 1.29
```

### Results vs. Stash 34.0

*Time control: 8+0.08, NULL - 1t, 16 MB, UHO_Lichess_4852_v1.epd*

```text
Elo: -12.60 +/- 12.04, nElo: -17.84 +/- 17.02
LOS: 2.00 %, DrawRatio: 38.38 %, PairsRatio: 0.83
Games: 1600, Wins: 456, Losses: 514, Draws: 630, Points: 771.0 (48.19 %)
Ptnml(0-2): [58, 211, 307, 179, 45], WL/DD Ratio: 1.56
```

## Features

### Board & Move Generation

* Hybrid Bitboard & Mailbox Representation
* Copy-Make State Stack
* 64-Bit Zobrist Hashing
* Magic Bitboards
* Legal Move Generation
  * Check & Double-Check Ray Detection
  * Pin Ray Detection
  * En Passant Discovered Check Validation
* 16-Bit Packed Move Encoding
* Stack-Allocated Move Lists (`ArrayVec`)
* 7-Stage Incremental Move Picker
* Static Exchange Evaluation (SEE)
  * X-Ray Slider Discovery
* Draw Detection
  * Threefold Repetition
  * 50-Move Rule
  * Insufficient Material Recognizer

### NNUE

* `2 x (768 -> 256) -> 1`
  * Horizontal King Mirroring
* Squared Clipped ReLU (SCReLU)
* Incremental Accumulator Updates
* SIMD Vectorized Inference (`std::simd`)
* Self-Play Datagen Pipeline (Viri Format)

### Search

* Iterative Deepening
* Transposition Table
  * Hardware Cache Prefetching (`x86_64` / `aarch64`)
* Aspiration Windows
* Dynamic Time Management
* Search
  * Principal Variation Search
  * Quiescence Search
  * Improving Heuristic
  * Killer Move Heuristic
  * Quiet History Heuristic (with Gravity)
  * Continuation History Heuristic (1-Ply Countermove & 2-Ply Followup)
  * MVV-LVA Capture Ordering
  * Razoring
  * Reverse Futility Pruning
  * Null Move Pruning
  * Internal Iterative Reductions (IIR)
  * Check Extensions
  * Late Move Pruning
  * Late Move Reductions
  * Bad Capture SEE Pruning

## UCI Options

| Name | Type | Default | Description |
|---|---|---:|---|
| Hash | spin | 16 | Hash table size in MB |

## Building

Rookbot uses Rust's `portable_simd` feature, which requires a **nightly** Rust toolchain.

```bash
git clone https://github.com/uribracha2611/RookBot.git
cd RookBot
rustup override set nightly
RUSTFLAGS="-C target-cpu=native" cargo build --release
```

## Usage

Rookbot communicates through the Universal Chess Interface (UCI) protocol.

```bash
./target/release/rookbot
```

You can use it with any UCI-compatible chess GUI, such as Arena or Cute Chess.

## Acknowledgements

* [Bullet](https://github.com/jw1912/bullet) for providing the NNUE training library used to train Rookbot's neural network.
* The [Stockfish Discord](https://discord.com/invite/GWDRS3kU6R) community for its help, advice, and support throughout development.
* The [Chess Engine Programming Discord](https://discord.gg/YctB2p4) community for its help, advice, and support throughout development.
