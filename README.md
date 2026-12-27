# dottedlines

A global-scale strategy game about land, cities and trade, written in Rust.
Everything you earn physically moves: ships and trucks carry goods between
cities, and you make money when they arrive.

This is the first playable version. It has one complete loop: claim land, found
cities, build ports and factories, trade, and grow.

![A game on Earth, on the flat map](docs/earth.png)

## Play

You need [Rust](https://rustup.rs) 1.95 or newer.

```
cargo run --release
```

On Linux you also need the usual X11 or Wayland libraries and OpenGL.

| Control | What it does |
| --- | --- |
| Drag, WASD | Move the map |
| Wheel | Zoom |
| E, C, P | Expand, found a city, build a port |
| Space, 1 to 4 | Pause, game speed |
| M, N | Globe or flat map, nation colours |
| F5, F9 | Quick save, quick load |
| Right-click, Esc | Cancel |

To move a trade route, click it and drag the line. Right-click a waypoint to
remove it.

The game runs taxes, security, trade and road building for you. You can take
over any of them: move a city's sliders, bend or close a route, redraw a
province, or turn off automatic roads.

## What is in the game

- **Worlds:** generated globes and flat maps in five sizes, plus Earth and the
  Mediterranean. Plates, wind, rain and rivers shape the generated ones.
- **Land:** pick a target and a budget, and your nation grows towards it. With a
  port, settlers can sail to other shores.
- **Provinces:** every city has one. Borders are automatic until you paint them.
- **Cities:** people need food and comforts. Taxes, crime and facilities affect
  their mood, and happy cities grow.
- **Buildings:** each has a size (how much it supports) and facilities (how well).
- **Rivals:** computer nations that play by the same rules as you.

Not in yet: combat, the tech tree, unit variants, aircraft, railways, trading
provinces and multiplayer.

## Modding

Goods, terrain, buildings, vehicles, rules, names and maps are all text files.
See [docs/modding.md](docs/modding.md).

## Code

| Folder | What it holds |
| --- | --- |
| `crates/sim` | The whole game without graphics. Every change goes through a `Command`, and the same commands always give the same game. |
| `crates/game` | The window, map drawing, panels and input. |
| `data` | The game's rules and maps. |
| `mods` | One folder for each mod. |

```
cargo test
cargo run --release -p dl-sim --example balance -- 5 1        # 5 years, seed 1
cargo run --release -p dl-sim --example balance -- 5 1 Earth
```

The second command plays a game between computer nations and prints how their
economies develop. It helps when you change the numbers in `data`.

## Credits

Elevation data: see [data/maps/CREDITS.md](data/maps/CREDITS.md). The font is
[B612](https://github.com/polarsys/b612) under the
[SIL Open Font License](assets/fonts/OFL.txt).
