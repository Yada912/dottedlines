# Modding

A mod is a folder in `mods` with a `mod.toml`:

```toml
name = "Swift Seas"
enabled = true
```

Turn mods on and off on the start screen. A `description` shows when the mouse
is over the name.

Next to `mod.toml`, add any of the files that exist in `data`: `goods.toml`,
`terrain.toml`, `buildings.toml`, `vehicles.toml`, `units.toml`, `weapons.toml`,
`tech.toml`, `divisions.toml`, `weather.toml`, `spies.toml`, `firms.toml`, `settings.toml`, `rules.toml`, `names.toml` and `icons.toml`.

- To **change** something, repeat its id with only the fields you want to change.
- To **add** something, use a new id and give every field it needs.
- To **make a variant**, use a new id, say `like = "id"`, and give only what
  differs.

The files in `data` explain what each field means. If something is wrong, the
game names the file and the entry. Mods load in the order of their folder names,
and later ones win. A save keeps the rules it was started with, so changing a mod
never breaks a running game.

## Structures, names and rivals

- **Icons** are lines and shapes in `icons.toml`. A building picks one by its id.
- **`water`** keeps a building on a coast. The game offers it only to cities with a
  big enough sea or lake.
- **Names** come from cultures in `names.toml`. A new `[cultures.id]` with its own
  roots and endings appears on the start screen at once.
- **Names of units** follow the patterns in `[units]` of `names.toml`, one list for each
  class, with words from the `words` of each culture. `called` in `units.toml` gives one
  kind of unit patterns of its own.
- **Difficulty levels** are the `[[ai.levels]]` in `rules.toml`. You can add more.
- **Speed, height and depth** settings, and what factories add to building speed,
  are in `rules.toml` too.

## Technology and divisions

A technology is an entry in `tech.toml`. It appears in the tree by itself, in the
row of its `branch` and at its `year`. This one makes tank guns hit harder:

```toml
# tech.toml
[tungsten_rounds]
name = "Tungsten rounds"
branch = "land"
year = 18
cost = 50000
days = 420
needs = ["smoothbore"]
slot = "gun"
on = ["armour"]
price = 0.05
arms = { damage = 1.3 }
```

- `slot` is the place it takes in a unit. The newest known part in a slot is used,
  unless a design says otherwise.
- `nation = { build = 1.1 }` helps the whole nation instead.
- A unit, building or road with `tech = "tungsten_rounds"` waits for it.

A division is a name and what it has, by unit id, in `divisions.toml`. All of its
units have to come from the same building.

## Weather and spies

Kinds of weather are in `weather.toml`. Each says in which climate it forms and
what it does there. Spy operations are in `spies.toml`, and a new one appears on
the Spies screen by itself:

```toml
# spies.toml
[burn_the_docks]
name = "Burn the docks"
about = "Keeps a structure closed for a long time"
group = "sabotage"
at = "structure"
depth = 0.7
cost = 5000
days = 40
chance = 0.45
caught = 0.4
anger = 35
breaks = 60
```

How much weather there is, what networks and agencies cost, and how trust grows and
heals are in `rules.toml`, `[weather]` and `[spies]`. Jobs, wealth, air travel and how war cuts
trade are in `[market]`. Sea ice is in `[ice]`, and a unit
with `icebreaker = true` opens a way through it.

## A new unit, step by step

This is `mods/coastal-war`, which is included and turned off.

1. **A weapon.** The coastal missile is the ship missile with more range:

   ```toml
   # weapons.toml
   [coastal_missile]
   like = "ship_missile"
   name = "Coastal anti-ship missiles"
   range_km = 220
   magazine = 6
   ```

2. **A base to raise it at.** Any building with `role = "military"` works, and
   cities can build it at once:

   ```toml
   # buildings.toml
   [coast_guard]
   like = "barracks"
   name = "Coast guard base"
   cost = 1600
   supports = 4
   ```

3. **The unit.** `class` picks its symbol and what enemies can prioritise.
   `ai_weight` makes computer nations buy it too:

   ```toml
   # units.toml
   [coastal_battery]
   name = "Coastal missile battery"
   domain = "land"
   class = "missile_site"
   from = "coast_guard"
   cost = 1700
   # ... and the rest of its fields
   weapons = ["coastal_missile"]
   ```

4. **A variant.** A submarine that is harder to hear:

   ```toml
   [quiet_submarine]
   like = "submarine"
   name = "Quiet attack submarine"
   cost = 7400
   signature = 0.35
   ```

5. **Try it.** Put it in the skirmish forces, switch the mod on and press
   Skirmish:

   ```toml
   # rules.toml
   [war.skirmish]
   coastal_battery = 2
   quiet_submarine = 1
   ```

## What you can change

| To change | Edit |
| --- | --- |
| Range, damage, accuracy, guidance, interception | `weapons.toml` |
| Speed, radar, jamming, stealth, cost, upkeep, repair | `units.toml` |
| Training levels, jamming strength, repairs, when computer nations go to war | `[war]` in `rules.toml` |
| What factories make and need | `buildings.toml` |
| Prices, demand and where goods are found | `goods.toml` |
| Speed on open ground, climate, farm output | `terrain.toml` |
| Kinds of road and rail, their price and speed | `levels` under `[road]` in `rules.toml` |
| Village, town, city and metropolis sizes | `ranks` under `[city]` in `rules.toml` |
| Sharing provinces, their budget, and when they upgrade by themselves | `[province]` in `rules.toml` |
| Mines, rigs, forward bases, airstrips, depots | `buildings.toml`, `role = "outpost"` |
| How many small islands a world has | `[world]` in `rules.toml` |
| Growth, crime, taxes, tariffs, game speeds | `rules.toml` |
| Names of nations, cities and units | `names.toml` |

The limit at year 35 is only in the data: a mod can add newer weapons today. New kinds
of behaviour, such as a new way of moving or a new class of unit with its own
symbol, still need code.

## Maps

Put a `.toml` file in `data/maps`, or in a `maps` folder inside your mod. It
appears on the start screen.

A flat map from a picture:

```toml
name = "My island"
shape = "flat"
width = 160                  # cells
height = 100
cell_km = 10                 # how large a cell is
heightmap = "my-island.png"  # greyscale, 8 or 16 bit
height_range = [-500, 2000]  # metres for black and white; 0 is the coast
lat_range = [30, 45]         # decides the climate
```

A globe:

```toml
name = "My planet"
shape = "globe"
size = 64                    # a globe has 10 * size^2 + 2 cells
cell_km = 70
heightmap = "my-planet.png"  # twice as wide as it is tall
height_range = [-8000, 8000]
```

Leave out `heightmap` to generate the land. Then `land = 0.4` sets how much of it
there is and `seed = 12` fixes the result.

Narrow water can close when cells are large. `straits` forces it open, and
`lon_range` tells a flat map which longitudes it covers:

```toml
lon_range = [-10, 42]
straits = [[-6.5, 35.95, -4.5, 36.0]]   # from lon, lat to lon, lat
```

Maps can have 400 to 1,500,000 cells. The built-in sizes run from 16,000 to
400,000.

## Companies

`firms.toml` holds the trades that private companies work in: what they build, which
port or airport they keep vehicles at, their names and how often they are founded.
What they earn and how tax, trust and wars change their plans is in `[firms]` of
`rules.toml`. `price` in `vehicles.toml` is what a company pays for a vehicle, and
`earns` in `buildings.toml` what its customers bring in a day. With `customers` a building
serves that many thousand people per size level, like shops and banks do.
`people` and `prosper` in `[firms]` decide how many companies a nation has room for.

## Taxes

Each `[[levy]]` in `rules.toml` is a national tax: what it is `on`, its first and highest rate,
and what it takes from mood, wealth, growth, companies, trade and trust. `[taxes]` holds what
the game thinks people can bear.

## Government

How a government divides its money is up to the player. How fast it spends, how much
land it wants and what forces may cost is in `[policy]` of `rules.toml`.

`[govern]` holds what makes a city well governed and what that brings. Each `[[focus]]` is
something a province can put first; add your own. Buildings with `role = "government"`
help their province, or every province with `nationwide = true`.

`[support]` in `rules.toml` holds what the state can do for companies: the largest grant,
what loans cost and how much of a company the state may own.

Each `[[aim]]` is a focus for the autopilot: its priorities, how happy taxes leave people, which
forces and technologies it likes, and how it fights. Add your own and it shows up on the
Nation screen. `[staff]` holds when a sea route is dangerous and how ships guard it.

## Tips

`tips.toml` holds the words on the Economy tab: what each source of income depends on, and
the tips for it. Words in braces are filled in by the game. A mod can rewrite them. When a
tip shows up is decided in the code, so a new id does nothing.

## Diplomacy

`[diplomacy]` in `rules.toml` holds what treaties, embargoes and broken promises do to
trust. Each `[[diplomacy.acts]]` is a step on the Diplomacy screen, with its price, what it
does to trust and the trust others need to agree.

## Plans, roads and storms

`[plans]` in `rules.toml` says how far ahead governments plan, how fast plans collect
money and how long others keep off planned land. `[road.web]` holds what links, loops
and better roads bring a city. In `units.toml`, `wing = { id = count }` gives a unit the
aircraft or troops it comes with. In `weather.toml`, `classes` holds the categories of a
kind of storm, whose names are in `names.toml`.

## Custom rules

`settings.toml` holds the sliders of the Custom rules page and its presets. A setting
multiplies, divides or replaces numbers in any other file, named by a path such as
`units.*.cost`. A mod can add settings for its own numbers, in new groups too.
