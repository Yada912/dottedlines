# dottedlines

A global-scale strategy game about land, trade and war, written in Rust.
Everything you earn physically moves: ships and trucks carry goods between
cities, and you make money when they arrive.

This is version 0.1. Claim land, found cities, trade, raise forces, and fight over
what you can't agree on.

![A war between two nations](docs/war.png)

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
| Space, 1 to 5 | Pause, game speed |
| - and + | Half, quarter and eighth time, and back |
| M, N | Globe or flat map, nation colours |
| Click, Shift-drag | Select a unit, or several |
| Right-click | Send the selected units: move, attack, board or land. Aircraft patrol there, or escort the unit you click |
| Click a structure | Open it in the bottom bar |
| G, H | Group, stop |
| F | Weapons free, tight or hold |
| V, T | Patrol, strike a place |
| L | Technology, unit designs and divisions |
| I | Spies: networks, espionage and sabotage |
| Y | Nation: autopilot, focus and national taxes |
| U | Military: areas of operation, army, navy and air force |
| K | Weather: clouds, temperature, rain and sea ice |
| R, B | Radar and jammers on or off, show radar reach |
| F5, F9 | Quick save, quick load |
| Esc | Cancel |

**Start** begins with an empty world. **Skirmish** begins with cities and forces
on both sides, already at war, which is the quickest way to see the military side.

To move a trade route, click it and drag the line. Right-click a waypoint to
remove it.

The game runs taxes, security, trade and road building for you. You can take
over any of them: move a city's sliders, bend or close a route, redraw a
province, or turn off automatic roads.

## What is in the game

![Earth on the flat map](docs/earth.png)

- **Worlds:** generated globes and flat maps in five sizes, plus Earth and the
  Mediterranean. Plates, wind, rain and rivers shape the generated ones.
- **Land:** pick a target and a budget, and your nation grows towards it. With a
  port, settlers can sail to other shores.
- **Provinces:** every city has one, and up to three cities can share. Click its land to
  open it. Within a monthly budget it can harvest deposits, expand to a size you
  set, and upgrade buildings, either when needed or up to a level. Borders are
  automatic until you paint them.
- **Cities:** people need food and comforts. Taxes, crime and facilities affect
  their mood, and happy cities grow.
- **Buildings:** each has a size (how much it supports) and facilities (how well).
  Factories speed up all work in their city, in linked cities and in nearby ones.
  Attacks slow it down.
- **Building anywhere:** structures and units stand exactly where you click. Put a
  structure on the same kind to enlarge it, or on a city to attach it. Mines,
  offshore rigs and platforms, forward bases, airstrips, depots and fixed defences
  stand on their own. A forward base claims land, even on a tiny island.
- **Settlements:** a village grows into a town, a city and a metropolis. Cities can
  stand right next to each other, and two big neighbours can become one.
- **Roads:** lay roads, highways and railways from any place to any other, and
  upgrade them. Roads between growing cities improve by themselves. Units and trade use them to go faster.
- **Control:** the bottom bar builds, shows what is inside each base and ship, and
  gives orders: weapons free, tight or hold, EMCON, speed, height and depth. Groups
  can attack, defend or hunt by themselves, against a nation you choose.
- **Forces:** 67 kinds of companies, ships, submarines, flights, satellites and missile silos,
  with technology up to year 35. Each needs a base, costs upkeep, and moves at a pace
  set by the terrain.
- **Names:** each unit is named after its nation's culture and its home, such as the 3rd
  Hartmouth Rifles or the RCNS Aurora, and you can rename it.
- **Technology:** 112 technologies in seven branches, from year 0 to 35. Research
  costs money and time, and runs by itself or by your queue. New units get the new
  parts at once. Units in service get them at a base or near supplies, a few at a
  time, and you choose who goes first.
- **Unit designs:** make your own variants of any unit by choosing its parts:
  cheaper, faster, harder to find or harder to kill. Price, upkeep and repairs follow.
- **Divisions:** raise a whole division at once, such as four infantry companies
  with tanks, artillery and air defence. It is one marker that moves as one, and it
  can be split. Change the presets or write your own.
- **Helicopters:** attack flights for the army, submarine hunters that fly from
  frigates and destroyers, and airmobile infantry.
- **Crews:** recruit, trained, veteran and elite. Better crews aim better and act
  further on their own. You set how they fight, move, hide and fall back.
- **Fog and electronic warfare:** you see only what your units, radars and
  satellites find. Radar shows you the enemy and shows the enemy where you are.
  Jammers blind it, and some missiles follow it home.
- **Missiles:** cruise and ballistic missiles cross the map and can be shot down
  by ground batteries, ships and aircraft.
- **Aircraft:** pick flights on an airbase, then click to patrol, attack or escort.
  A patrol keeps to a zone, meets enemies in it and can fly in turns. With air
  refuelling on, tankers go along. You can also place refuelling points yourself.
- **Landings:** ships carry troops to a coast, and carriers bring aircraft.
- **Worlds:** continents drift and collide, which raises mountain chains, island arcs
  behind deep trenches, volcanic chains and archipelagos. Rivers run from the wet
  mountains to the sea.
- **Economy:** ports take bigger ships as they grow, trucks trade across borders and
  airports fly people between cities. People need work, and those who earn more buy
  more. War halves the trade between two nations, and more as it drags on. Point at
  a bar in a city to see what makes it up.
- **Government:** it runs the nation by four priorities: economy, industry, land and
  military safety. It shows what comes next and what it costs. Each province can be
  left to it, follow a plan of its own or wait for you.
- **Capital and offices:** cities near the capital, on good roads or with government offices
  are governed better, which brings growth, taxes, faster building and less crime. The
  capital can move, and losing it in a war shakes the whole nation.
- **Focus:** each province can put minerals, industry, trade, people or defence first and
  still follow the nation in part. Click its land to see what it builds side by side, what
  comes next, and how far it strays from national policy.
- **Autopilot:** the Nation screen (Y) runs everything by a focus you pick: balance,
  prosperity, industry, expansion, fortress, sea power or conquest. It builds, settles, sets
  taxes, studies, raises units, trades and signs treaties, and writes down what it decided.
  Each part can be switched off, and what you order yourself is left alone.
- **National taxes:** income, sales and property tax, company tax and tariffs, on the second
  page of that screen. Trying a rate shows what it does to money, happiness, wealth, work,
  crime, growth and companies. Cities that are unhappy or could pay more are listed.
- **Military:** a screen (U) sorts provinces into areas of operation. In each area the army,
  navy and air force have a number of units and a way to operate. Warships escort merchants
  on dangerous routes and patrol the others by themselves.
- **Planned things** show on the map: land that will be claimed is hatched, and signs beside a
  city show its planned buildings and the units on their way.
- **Diplomacy:** a screen (O) shows what you earn from each nation, what state it is in and
  how much it trusts you. Talks, aid, trade deals, pacts and alliances calm things down;
  expelled spies, embargoes and ultimatums put pressure on. Allies join your wars, and
  a war without a reason costs the trust of everyone.
- **Plans:** press Plan (J) and order as usual. Buildings, land, roads, units and borders
  then wait in a queue, collect money and start on the day or at the share of the price
  you choose. Others keep off free land you plan to use. The government and the
  computer nations plan the same way, so nobody wins by clicking faster.
- **Defence:** provinces post guards at cities, bases, mines or borders, and send
  aircraft, ships or troops when an enemy comes near.
- **Experience:** units learn from fights and exercises and get better in small steps.
  With enough of it they can be trained for the next level, which is the real jump.
- **Custom rules:** more than 50 sliders on the start screen, from mine yield to damage
  and building time, with presets.
- **Companies:** people start their own, which build mines, factories, ships, airports and
  laboratories. You tax them, buy or seize what they have, or sell and lease them yours.
  High taxes and seizures stop them from growing.
- **Support:** in the Companies tab, pay a part of what a trade builds, give it a tax
  break, or start a new company. Open a company to give or lend it money or buy a part of it.
- **Tips:** the Economy tab says what would help each source of income, with a guess at what
  it brings and a button that does it. Hints on buildings, taxes and security show what a
  change does to a city in time.
- **Sea ice:** cold seas freeze in winter and close to ships. Harbours near ice keep
  icebreakers of their own, and an icebreaker ship opens a way for your fleet.
- **Time:** a fictional calendar from year 0, with day and night on the map. Every speed
  can be slowed to a half, a quarter or an eighth.
- **Road webs:** many links, loops and railways bring a city more trucks, wealth, growth
  and faster building. Upgrade one road, or all of them at once.
- **Building:** size and facilities grow side by side. Better facilities raise more units
  at once, and ships come with their aircraft or troops, unless you want them empty.
- **Weather:** storms have names and categories. Rain, hurricanes, gales, snow, sandstorms and fog follow the climate of
  the world and the season, so deserts are dry and green land is wet. They slow
  units and trade, hide them from eyes and radar, change harvests, and storms keep
  aircraft on the ground.
- **Spies:** pay for a network in another nation, then steal technology or money,
  watch its forces, or sabotage a structure, a city, its bases or its research.
  Train your agency to do better and your guard to stop others. Spies who are
  caught cost you trust, and that can mean war.
- **Relations:** trade builds trust, war and caught spies destroy it, and nations
  attack those they don't trust.
- **Rivals:** up to eleven computer nations, each with its own difficulty. Names of
  nations and their cities belong together.

Not in yet: cargo aircraft, trading provinces, landings by computer nations, and
multiplayer.

## Modding

Goods, terrain, buildings, vehicles, units, weapons, technology, divisions,
weather, spy operations, rules, names and maps are all text files. Mods switch on and off on the start screen. See [docs/modding.md](docs/modding.md).

## Code

| Folder | What it holds |
| --- | --- |
| `crates/sim` | The whole game without graphics. Every change goes through a `Command`, and the same commands always give the same game. |
| `crates/game` | The window, map drawing, panels and input. |
| `data` | The game's rules and maps. |
| `mods` | One folder for each mod. |

[docs/graph.md](docs/graph.md) lists every module, what it offers and what it uses.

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
