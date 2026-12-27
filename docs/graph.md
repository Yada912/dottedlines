# Map of the code

Made by `cargo run -p dl-sim --example graph`. Don't edit it by hand.

`sim` is the game without graphics, `game` is the window. In both, most functions are
methods on `Game` or `Play`, split over modules by subject.

## game/app (100 lines)

Switches between the menu and a running game.

- types: App
- functions: new
- uses: game/menu, game/play

## game/forces (950 lines)

The panels for units, bases, contacts, war and peace.

- types: Tab
- functions: tabs, forces, doing, units_panel, can_strike, command_bar, contact, world_tab
- uses: game/hud, game/play, game/style, game/symbols, sim/content, sim/game, sim/units
- used by: game/hud, game/play

## game/hud (1100 lines)

The panels around the map.

- functions: date, hud, figure, right
- uses: game/forces, game/menu, game/play, game/style, sim/content, sim/game, sim/units
- used by: game/forces

## game/main (50 lines)

The dottedlines window. Finds the data folder and starts the app.


## game/map_gl (400 lines)

Draws the ground: one mesh for the whole world, shaded from per-cell textures.

- types: MapGl
- functions: new, set_land, paint, destroy
- uses: game/view, sim/grid
- used by: game/menu, game/overlay, game/play

## game/menu (450 lines)

The first screen: choose a world, see it turn, and start or load a game.

- types: Choice, Menu, Save
- functions: new, close, show, save_list, list_saves
- uses: game/map_gl, game/style, game/view, sim/content, sim/game, sim/worldgen
- used by: game/app, game/hud, game/play

## game/overlay (450 lines)

Everything drawn on top of the ground: routes, vehicles, cities and signs.

- functions: ground, route_lines, draw_overlay, vehicle_position, scale_bar, place_name, owner_of_province
- uses: game/map_gl, game/play, game/style, game/symbols, game/view, sim/content, sim/game, sim/grid
- used by: game/symbols

## game/play (900 lines)

A running game: time, tools and what a click does.

- types: Tool, Select, Exit, MovingVia, Play
- functions: new, close, go_to, show, pick_units, give, switch_radar, toggle_group, set_speed, land, send, say, budget, refresh_plan, open_menu, save, load, build, upgrade, mode_name
- uses: game/forces, game/map_gl, game/menu, game/style, game/symbols, game/view, sim/content, sim/game, sim/land, sim/units
- used by: game/app, game/forces, game/hud, game/overlay, game/symbols

## game/style (250 lines)

Colours, fonts and small widgets shared by every screen.

- functions: apply, bold, panel, frame, title, section, row, label, meter, primary, money, gain, people, rgb
- used by: game/forces, game/hud, game/menu, game/overlay, game/play, game/symbols

## game/symbols (700 lines)

Drawing units, contacts, missiles and shots on the map.

- types: Side, Marker, Effect
- functions: symbol, icon, side_of, unit_pos, draw_forces, draw_garrison
- uses: game/overlay, game/play, game/style, sim/combat, sim/content, sim/game, sim/sense, sim/units
- used by: game/forces, game/overlay, game/play

## game/view (300 lines)

The camera. It turns cell positions into screen positions and back, for the globe and for flat maps.

- types: Projection, Camera, Uniforms
- functions: new, is_globe, toggle, update, zoom_by, drag, look_at, zoom_to_cells, cell_size, project, unproject, globe_radius, uniforms, wrap
- uses: sim/grid
- used by: game/map_gl, game/menu, game/overlay, game/play

## sim/ai (250 lines)

Rival nations. They play through the same commands as a person.

- functions: site_score, suggest_start, place_rivals, think, best_site
- uses: sim/content, sim/game, sim/grid

## sim/combat (750 lines)

Shooting, missiles, interception, and taking land.

- types: Target, Missile, Shot, ShotKind
- functions: weapon_reach, reach, strike_reach, can_strike, fight, fly_missiles, capture, seize, take_city
- uses: sim/content, sim/game, sim/grid, sim/units
- used by: game/symbols, sim/game, sim/sense

## sim/content (850 lines)

Everything a mod can change, loaded from TOML files.

- types: Good, Need, Deposit, Terrain, Role, BuildingKind, Mode, VehicleRole, VehicleKind, Rules, LandRules, CityRules, TradeRules, RoadRules, AiRules, WarRules, Tier, Domain, Class, Guidance, Weapon, UnitKind, Names, NationName, Content, ModInfo
- functions: name, has_radar, emits, installed_mods, switch_mod, load, building
- uses: sim/maps
- used by: game/forces, game/hud, game/menu, game/overlay, game/play, game/symbols, sim/ai, sim/combat, sim/economy, sim/game, sim/land, sim/scenario, sim/sense, sim/trade, sim/units, sim/war, sim/worldgen

## sim/economy (300 lines)

What cities make, use, build and pay.

- functions: price_at, price, run_cities, upgrade_cost, build, best_harbour, upgrade, advance_building
- uses: sim/content, sim/game

## sim/game (650 lines)

The state of a game, the commands that change it, and the clock.

- types: Game, Nation, Ledger, City, Building, Work, Upgrade, Lane, Vehicle, Place, Cargo, Settlers, Front, Event, Tone, Payment, Command
- functions: running, total, building, port, housing, storage, usable, other, new, day, apply, step, step_part, own_city, lane, own_lane, valid, pay, tell, new_id, settler_kind
- uses: sim/combat, sim/content, sim/grid, sim/noise, sim/sense, sim/units, sim/war, sim/worldgen
- used by: game/forces, game/hud, game/menu, game/overlay, game/play, game/symbols, sim/ai, sim/combat, sim/economy, sim/land, sim/save, sim/scenario, sim/sense, sim/trade, sim/units, sim/war

## sim/grid (300 lines)

The cell grid under every map.

- types: Shape, Grid
- functions: new, len, is_empty, is_globe, near, dist, nearest, uv, at_uv, within, lon_lat, from_lon_lat
- used by: game/map_gl, game/overlay, game/view, sim/ai, sim/combat, sim/game, sim/land, sim/maps, sim/path, sim/trade, sim/war, sim/worldgen

## sim/land (500 lines)

Claiming land, founding cities and drawing provinces.

- types: ExpandPlan
- functions: can_start, start, claim_cost, plan_expansion, expand, land_settlers, advance_fronts, city_cost, can_found, found_city, paint, reset_province, refresh_borders
- uses: sim/content, sim/game, sim/grid
- used by: game/play

## sim/lib (50 lines)

The dottedlines simulation.


## sim/maps (150 lines)

Map presets: a small TOML file, with an optional greyscale height image.

- types: MapFile
- functions: read, is_globe, spec
- uses: sim/grid, sim/worldgen
- used by: sim/content

## sim/noise (100 lines)

Gradient-free value noise and a small random number generator.

- types: Rng
- functions: new, next, f32, range, below, value, fbm
- used by: sim/game, sim/worldgen

## sim/path (100 lines)

Finding ways across the grid.

- types: Reach
- functions: path, explore, find
- uses: sim/grid

## sim/save (50 lines)

Saving and loading.

- functions: to_bytes, from_bytes, save, load
- uses: sim/game

## sim/scenario (150 lines)

Ready-made situations, to try the war side without years of building.

- functions: start_skirmish
- uses: sim/content, sim/game, sim/units

## sim/sense (300 lines)

What each nation can see: sight, radar, sonar, listening and satellites.

- types: Contact
- functions: emits, clear_air, list_jammers, sense, sight
- uses: sim/combat, sim/content, sim/game, sim/units
- used by: game/symbols, sim/game

## sim/trade (500 lines)

Routes, and the vehicles that carry goods along them.

- functions: sea_way_from_port, open_sea_lanes, connect_roads, route_via, supply_vehicles, move_vehicles
- uses: sim/content, sim/game, sim/grid

## sim/units (1500 lines)

Units: raising, training, grouping, orders and movement.

- types: Unit, Host, Order, Behaviour, Fire, Movement, Radar, WhenLow, Job
- functions: unit, unit_index, kind_of, own_unit, km_between, toward, support, can_raise, raise, run_military, add_unit, is_supplied, drill_cost, drill, group, behave, disband, order, pace, on_road, refresh_roads, can_host, move_units, stand_down, resupply, use_judgement, fall_back, bury, route_of, military_bases
- uses: sim/content, sim/game
- used by: game/forces, game/hud, game/play, game/symbols, sim/combat, sim/game, sim/scenario, sim/sense, sim/war

## sim/war (450 lines)

War and peace, and how computer nations arm themselves and fight.

- types: War
- functions: between, other, at_war, enemies, declare_war, offer_peace, seat, fall, strength, plan_wars, lane_safe
- uses: sim/content, sim/game, sim/grid, sim/units
- used by: sim/game

## sim/worldgen (650 lines)

Building a world, either from moving plates or from a height image.

- types: MapSpec, Heights, World
- functions: is_water, is_coast, sea_at, km, generate
- uses: sim/content, sim/grid, sim/noise
- used by: game/menu, sim/game, sim/maps

## Commands

Every change a player or computer nation can make (`sim/game`):

Start, Expand, FoundCity, Build, Upgrade, SetTax, SetSecurity, SetAuto, RenameCity, Paint, ResetProvince, RouteVia, OpenRoute, AutoRoads, Raise, CancelRaise, Order, Behave, Drill, Group, Disband, DeclareWar, OfferPeace
