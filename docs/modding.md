# Modding

A mod is a folder in `mods` with a `mod.toml`:

```toml
name = "Swift Seas"
enabled = true
```

Next to it, add any of the files that exist in `data`: `goods.toml`,
`terrain.toml`, `buildings.toml`, `vehicles.toml`, `rules.toml` and `names.toml`.

- To **change** something, repeat its id with only the fields you want to change.
- To **add** something, use a new id and give every field it needs.

```toml
# mods/swift-seas/vehicles.toml
[freighter]
speed_kmh = 60
```

`mods/swift-seas` is a working example that is turned off. The files in `data`
explain what each field means. If something is wrong, the game names the file and
the entry when it starts.

Mods load in the order of their folder names, and later ones win. A save keeps
the rules it was started with, so changing a mod never breaks a running game.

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
