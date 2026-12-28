# dottedlines

Strategy game in Rust. `crates/sim` is the whole game without graphics,
`crates/game` is the window (egui, OpenGL). Numbers and content are in `data`.

## Find things cheaply

1. Read `docs/graph.md` first. It lists every module, its functions and its links.
2. `grep -n "fn name"` in the one module it points to, then read only that part.
3. The header of each file in `data` explains its fields. Don't search the code
   for what a field means.

Don't read whole source files, `Cargo.lock` or `data/maps`.

## Rules the code depends on

- The same commands must give the same game. In `sim`: no clock, no `HashMap`
  iteration, no randomness except `self.rng`.
- Players and computer nations change the game only through `Game::apply`.
- Units act on `contacts` (what their nation has found), never on enemy units
  directly. Anything else breaks the fog of war.
- New numbers go in `data`, so mods can change them.
- Changing a saved struct changes the save format: raise the number in `save.rs`.
- One `step_part` is ten minutes (war), one `step` is an hour (economy).

## Recipes

- **Unit, weapon, building or good:** only `data`. `like = "id"` makes a variant.
- **Outpost (mine, forward base, rig):** `role = "outpost"` in `data/buildings.toml`;
  its header explains `stands`, `serves`, `supplies` and `harvest`.
- **Names:** patterns and words in `data/names.toml`, put together in `names.rs` (`unit_name`).
- **Unit ability:** field in `RawUnit` and `UnitKind` (`content.rs`), use it in
  `units.rs`, `sense.rs` or `combat.rs`, show it in `forces.rs`, explain it in the
  header of `data/units.toml`.
- **Command:** variant in `Command` and its arm in `apply` (`game.rs`), the work in
  the module it belongs to, a button in `forces.rs` or `hud.rs`, a test.
- **Technology or part:** only `data/tech.toml`; its header explains the fields. What
  units carry is worked out in `tech.rs` (`assemble`). Read a unit's numbers with
  `kind_of(unit)` or `standard(nation, design)`, not from `content.units`.
- **Division preset:** only `data/divisions.toml`; the work is in `division.rs`.
- **Weather:** a kind only in `data/weather.toml`, effects in `weather.rs` (`sky_effect`).
- **What makes a city rich or happy, flights, border roads, war and trade:** `market.rs`,
  numbers in `[market]`. Sums are lists of causes (`Parts`), which `hud.rs` shows.
- **Government, priorities, guards and reactions:** `policy.rs`, numbers in `[policy]`. The
  four areas are steps from `province.rs`, `ai.rs` and `war.rs`; screens in `government.rs`.
- **Plans (things decided but not started):** `plans.rs`, numbers in `[plans]`. A command that
  can wait gets an arm in `sketch` and in `as_plan` (`plans.rs` of `game`). Governments and
  computers use `intend`, so they never build at once.
- **Capital, offices, focus of a province:** `govern.rs`, numbers in `[govern]` and `[[focus]]`;
  panels in `provinces.rs` of `game`.
- **Treaties, embargoes, trade books between nations:** `diplomacy.rs`, steps in
  `[[diplomacy.acts]]`. Ask `trade_cut` and `tariff`, not the numbers in the data.
- **Autopilot:** `[[aim]]` in `data/rules.toml`; jobs in `autopilot.rs`, building in `policy.rs`,
  screen in `nation.rs` of `game`. Check with `balance -- 3 1 - "Sea power"`: no aim should fall
  or end far behind the rivals.
- **High command, areas, escorts, sea patrols:** `staff.rs`, numbers in `[staff]`; screen in
  `military.rs` of `game`. Units it leads have `Mission::Command`.
- **National taxes:** `[[levy]]` and `[taxes]`; `taxes.rs`. `tax_forecast` compares rates.
- **Road webs:** `network.rs`, numbers in `[road.web]`.
- **Custom rules:** only `data/settings.toml`; paths to numbers are changed before the data is
  read (`settings.rs`). A new number worth changing gets an entry there.
- **What crews learn:** `crew.rs`, numbers in `[war.crews]` and `[[war.tiers]]`. Use
  `crew(unit)` for hits and dodging and `unit_upkeep(unit)` for costs.
- **Companies:** trades in `data/firms.toml`, numbers in `[firms]` of `data/rules.toml`, the
  work in `firms.rs` of `sim` and the Companies tab in `firms.rs` of `game`. Pay whoever
  runs a building or vehicle with `earn(firm, nation, amount)`.
- **Help for companies:** `support.rs`, numbers in `[support]`; screens in `firms.rs` of `game`.
- **Tips and forecasts:** `advice.rs`, those for the whole nation in `suggest.rs`; words in `data/tips.toml`. `outlook(city)` is what a city
  comes to, so compare two of them to show what a change does.
- **World shape:** `plates.rs`; look at it with `cargo run --release -p dl-sim --example world`.
- **Sea ice:** `ice.rs`, numbers in `[ice]` of `data/rules.toml`. Charts: `charts.rs`.
- **Spy operation:** only `data/spies.toml`; a new effect goes in `spies.rs`.
- **Class of unit:** `Class` in `content.rs`, a symbol in `symbols.rs`.
- **Panel:** `hud.rs` for economy, `forces.rs` for military, `lab.rs` for technology,
  `spies.rs` for spies, widgets in `style.rs`.
- **Start situation:** `scenario.rs`; its forces are in `data/rules.toml`.

## Check

```
cargo test -p dl-sim --test war        # only the file you touched
cargo fmt --all && cargo clippy --all-targets -- -D warnings
cargo run -p dl-sim --example graph    # after adding or renaming public items
cargo run --release -p dl-sim --example balance -- 5 1   # after changing numbers
```

Run the whole `cargo test` once, before a push. To look at the game, start it with
`cargo run --release` and press Skirmish.

## Style

Short words in the interface and in comments. A comment says why, not what. No new
crates for something the standard library or a few lines can do.
