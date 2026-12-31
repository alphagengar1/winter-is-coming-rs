# Seasons: plan, split by file

Built against `docs/seasons-design.md`. Each piece owns its files; no two pieces running at the same
time touch the same file. Each piece is built in its own copy of the repo, reviewed by a fresh
reader against the design, fixed, and only then merged. Only one cargo build runs at a time on the
whole machine (a shared lock: `cargo1`).

## Stage 0: proof tools (before any season code)

| Piece | Files |
|---|---|
| Off-screen frames | `winter-render/src/metal.rs` |
| Picture tool `--snapshot` | `winter-app/src/snapshot.rs`, `winter-app/src/mac/mod.rs`, `winter-app/src/mac/app.rs` (the "unsupported" stub only) |
| Pinned-state test, steady clock | `winter-app/src/model.rs` |
| Winter pictures and their hashes | `docs/seasons/winter-hashes.txt`, `docs/seasons/before/` |

## Stage 1: the engine (four pieces at once)

Before they start, one small commit adds `Flake::tint` and moves the PNG writer to
`winter-render/src/png.rs` so every piece can save pictures.

| Piece | Owns | Does |
|---|---|---|
| A. Core | `winter-core/src/{season,fall}.rs` (new), `flakes.rs`, `weather.rs`, `powder.rs`, `surfaces.rs`, `settings.rs`, `lib.rs`, `winter-core/tests/seasons.rs` (new), `winter-core/tests/settings_and_tuning.rs` | Design sections 2 and 3 |
| B. Drawing | `winter-render/src/{looks.rs (new), particles.rs, piles.rs, metal.rs, shaders.metal, lib.rs}`, `winter-render/examples/pile_demo.rs` (new), `winter-render/tests/looks.rs` (new) | Design section 4, with demo pictures of a pile of pieces |
| C. Hats | `winter-seasons/` (new crate: `Cargo.toml`, `src/lib.rs`, `src/hats.rs`, `examples/hat_sheet.rs`), `winter-festive/src/art.rs` (make the pixel-art helper public), root `Cargo.toml` (add the member) | Every hat as pixel art, with a picture sheet |
| D. Corner | `winter-app/src/mac/{corner.rs, petart.rs}` | The pet can wear any hat or none |

## Stage 2: joining up (two pieces at once, after stage 1 is merged)

| Piece | Owns | Does |
|---|---|---|
| E. Seasons crate and model | `winter-seasons/src/{lib.rs, autumn.rs, …stubs}`, `winter-app/src/{model.rs, snapshot.rs}`, `winter-festive/src/draw.rs` (light palettes), `winter-app/src/mac/app.rs` (`frame` only) | `spec`, `look`, `effective_settings`, `SnowModel::set_season`, drawing by season, one picture scene per season |
| F. App | `winter-app/src/mac/{app.rs (menu, settings, timer), prefs.rs, delegate.rs, calendar.rs (new)}` | Season menu, Season tab, calendar, no-season mode, hat wiring |

Then winter is checked against the saved pictures and the pinned test.

## Stage 3: the seasons, in order, each finished before the next

For each: numbers and pictures in its one file, tests in `winter-seasons/tests/<season>.rs`,
pictures taken with `--snapshot`, looked at, fixed, then reviewed by a fresh reader.

1. Autumn (`autumn.rs`)
2. Spring (`spring.rs`)
3. Confetti (`confetti.rs`)
4. Rain (`rain.rs`)
5. Halloween, Valentine's Day, New Year (`halloween.rs`, `valentines.rs`, `new_year.rs`)
6. Summer fireflies, if there is time (`winter-core/src/fireflies.rs`, `summer.rs`)

## Stage 4: finish

- One full review of the whole branch by fresh readers, then fixes.
- Winter pictures compared once more; saved-settings test with a copy of the real file.
- Memory and CPU measured once, with winter on, against today's installed build numbers.
- Notes, README, `docs/manual-tests.md`, and the report `docs/seasons-report.md`.
