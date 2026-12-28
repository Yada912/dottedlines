# Map of the code

Made by `cargo run -p dl-sim --example graph`. Don't edit it by hand.

`sim` is the game without graphics, `game` is the window. In both, most functions are
methods on `Game` or `Play`, split over modules by subject.

## game/advice (250 lines)

The money on the Economy tab with tips for each source, and what a change would do, in hints all over the interface.

- functions: income, effect_text, what_if
- uses: game/hud, game/play, game/style, sim/advice, sim/game, sim/plans

## game/app (100 lines)

Switches between the menu and a running game.

- types: App
- functions: new
- uses: game/menu, game/play

## game/bar (1900 lines)

The bar along the bottom: building, what is inside a base, and orders.

- types: Bar, Page, Rule, Side, Kinds
- functions: segments, bottom_bar, open_base, deposits, base_list
- uses: game/forces, game/hud, game/overlay, game/play, game/style, game/symbols, sim/content, sim/game, sim/province, sim/units
- used by: game/diplomacy, game/government, game/hud, game/military, game/nation, game/plans, game/play, game/provinces, game/spies

## game/charts (150 lines)

Charts of the climate that replace the colours of the map, and the small panel under the top bar that switches between them.

- types: Chart
- functions: chart_colors, weather_panel
- uses: game/map_gl, game/play, game/style
- used by: game/overlay, game/play

## game/custom (200 lines)

The page of custom rules on the start screen.

- functions: say, page, summary
- uses: game/hud, game/style, sim/settings
- used by: game/hud

## game/diplomacy (550 lines)

The screen for other nations: trade with them, the state they are in, and the steps that calm things down or put pressure on.

- types: Embassy
- functions: open_embassy, show_embassy, letters, embassy
- uses: game/bar, game/hud, game/play, game/spies, game/style, sim/content, sim/diplomacy, sim/game, sim/market, sim/tech, sim/war
- used by: game/play

## game/firms (450 lines)

The Companies tab: company tax, who runs what, and deals with them.

- functions: companies, owner_line, company
- uses: game/forces, game/hud, game/play, game/style, sim/firms, sim/game, sim/support, sim/taxes

## game/forces (1050 lines)

The panels for units, bases, contacts, war and peace.

- types: Tab
- functions: tabs, forces, doing, kind_facts, units_panel, change_plans, can_strike, contact, world_tab
- uses: game/hud, game/play, game/spies, game/style, game/symbols, sim/content, sim/game, sim/units
- used by: game/bar, game/firms, game/hud, game/play

## game/government (300 lines)

The Government tab of the bottom bar, and the defence of provinces.

- functions: first_policy, government_cards, government_line, province_defence
- uses: game/bar, game/hud, game/play, game/style, sim/game, sim/policy, sim/province, sim/units
- used by: game/menu

## game/hud (1650 lines)

The panels around the map.

- functions: date, hud, figure, right, causes, size_hint, facilities_hint
- uses: game/bar, game/custom, game/forces, game/menu, game/play, game/style, sim/content, sim/game, sim/market, sim/units
- used by: game/advice, game/bar, game/custom, game/diplomacy, game/firms, game/forces, game/government, game/lab, game/military, game/nation, game/plans, game/provinces, game/spies

## game/lab (1250 lines)

The technology screen: the tree, the player's unit designs and divisions.

- types: Page, Lab
- functions: open_lab, show_tech, lab
- uses: game/hud, game/play, game/style, game/symbols, sim/content, sim/division, sim/game, sim/tech
- used by: game/play

## game/main (50 lines)

The dottedlines window. Finds the data folder and starts the app.


## game/map_gl (500 lines)

Draws the ground: one mesh for the whole world, shaded from per-cell textures.

- types: Land, Paint, Sun, Skies, MapGl
- functions: new, set_ground, set_land, paint, destroy, terrain_colors
- uses: game/view, sim/grid
- used by: game/charts, game/menu, game/overlay, game/play

## game/menu (650 lines)

The first screen: choose a world, see it turn, and start or load a game.

- types: Choice, Menu, Save
- functions: new, close, show, save_list, list_saves
- uses: game/government, game/map_gl, game/style, game/view, sim/content, sim/game, sim/names, sim/settings, sim/worldgen
- used by: game/app, game/hud, game/play

## game/military (600 lines)

The screen of the forces: areas of operation, their branches, and the sea routes they look after.

- types: CommandRoom
- functions: open_command, show_area, command_room, route_guard, danger_word
- uses: game/bar, game/hud, game/play, game/spies, game/style, game/symbols, sim/content, sim/game, sim/policy, sim/staff, sim/units
- used by: game/play

## game/nation (600 lines)

The screen of the whole nation: running by itself with an aim, and taxes.

- types: Page, Office
- functions: effects, screen_open, close_screens, open_office, show_taxes, office
- uses: game/bar, game/hud, game/play, game/spies, game/style, sim/autopilot, sim/game, sim/taxes
- used by: game/play

## game/overlay (1050 lines)

Everything drawn on top of the ground: routes, vehicles, cities and signs.

- functions: ground, route_lines, draw_overlay, skies, daylight, vehicle_position, scale_bar, place_name, owner_of_province, road_line
- uses: game/charts, game/map_gl, game/play, game/style, game/symbols, game/view, sim/content, sim/game, sim/grid, sim/units
- used by: game/bar

## game/plans (300 lines)

Plan mode, and the Plans page of the Government tab.

- functions: funds, as_plan, toggle_planning, plan_switch, plan_cards, open_plans
- uses: game/bar, game/hud, game/play, game/style, sim/game, sim/plans

## game/play (1550 lines)

A running game: time, tools and what a click does.

- types: Tool, Select, Exit, MovingVia, Play
- functions: new, close, go_to, show, pick_units, give, switch_radar, toggle_group, charge_at, aim, defender, rate, set_speed, build_at, land, send, say, budget, refresh_plan, toggle_weather, open_menu, save, load, build, upgrade, mode_name
- uses: game/bar, game/charts, game/diplomacy, game/forces, game/lab, game/map_gl, game/menu, game/military, game/nation, game/spies, game/style, game/symbols, game/view, sim/advice, sim/content, sim/economy, sim/game, sim/land, sim/merge, sim/units
- used by: game/advice, game/app, game/bar, game/charts, game/diplomacy, game/firms, game/forces, game/government, game/hud, game/lab, game/military, game/nation, game/overlay, game/plans, game/provinces, game/spies, game/symbols

## game/provinces (350 lines)

How a city or province is governed, what it works on and what it puts first.

- functions: rule_meter, capital_line, work_list, share_bars, policy_lines, focus_cards
- uses: game/bar, game/hud, game/play, game/style, sim/content, sim/game, sim/market, sim/plans, sim/province

## game/spies (450 lines)

The screen for spies: networks in other nations, operations and the agency.

- types: Desk
- functions: feeling, open_desk, show_desk, desk, column
- uses: game/bar, game/hud, game/play, game/style, sim/game, sim/spies
- used by: game/diplomacy, game/forces, game/military, game/nation, game/play

## game/style (250 lines)

Colours, fonts and small widgets shared by every screen.

- functions: apply, bold, panel, frame, title, section, row, line, label, meter, primary, health, money, gain, people, rgb
- used by: game/advice, game/bar, game/charts, game/custom, game/diplomacy, game/firms, game/forces, game/government, game/hud, game/lab, game/menu, game/military, game/nation, game/overlay, game/plans, game/play, game/provinces, game/spies, game/symbols

## game/symbols (850 lines)

Drawing units, contacts, missiles and shots on the map.

- types: Side, Marker, Effect
- functions: symbol, icon, side_of, unit_pos, in_view, ring, trail, draw_forces, structure, corners
- uses: game/play, game/style, sim/combat, sim/content, sim/game, sim/sense, sim/units
- used by: game/bar, game/forces, game/lab, game/military, game/overlay, game/play

## game/view (300 lines)

The camera. It turns cell positions into screen positions and back, for the globe and for flat maps.

- types: Projection, Camera, Uniforms
- functions: new, is_globe, toggle, zoom_limits, update, zoom_by, drag, look_at, zoom_to_cells, cell_size, project, unproject, globe_radius, uniforms, wrap
- uses: sim/grid
- used by: game/map_gl, game/menu, game/overlay, game/play

## sim/advice (500 lines)

What would help: guesses at what a change does to a city, and tips for each source of income. The words are in `data/tips.toml`.

- types: Note, Tip, Outlook
- functions: against, outlook, with_building, effects, tips, tip
- uses: sim/content, sim/diplomacy, sim/firms, sim/game, sim/market, sim/province
- used by: game/advice, game/play, sim/content, sim/suggest, sim/taxes

## sim/ai (250 lines)

Rival nations. They play through the same commands as a person.

- functions: site_score, suggest_start, place_rivals, think, best_site, free_land
- uses: sim/game, sim/grid, sim/plans, sim/policy

## sim/air (650 lines)

Aircraft: sorties, patrol zones, escorts and refuelling in the air.

- types: RefuelPoint
- functions: goal_of, refuel_point, zone_km, place_refuel, remove_refuel, plan_refuelling, back_to_duty, fly, goes_along, go_along, keep_up, can_escort
- uses: sim/content, sim/game, sim/units
- used by: sim/game

## sim/autopilot (150 lines)

A nation that runs itself by an aim: what the player does not want to decide, from research to treaties. Building is in `policy.rs`, the forces in `staff.rs`.

- types: Aim, Note
- functions: autopilot, with_autopilot, runs, purpose, log, take_over, run_autopilots
- uses: sim/diplomacy, sim/game, sim/policy
- used by: game/nation, sim/content, sim/diplomacy, sim/policy, sim/spies, sim/tech, sim/war

## sim/combat (800 lines)

Shooting, missiles, interception, and taking land.

- types: Target, Missile, Shot, ShotKind
- functions: weapon_reach, reach, strike_reach, can_strike, fight, fly_missiles, capture, seize, take_city
- uses: sim/content, sim/game, sim/grid, sim/province, sim/units
- used by: game/symbols, sim/game, sim/sense

## sim/content (1550 lines)

Everything a mod can change, loaded from TOML files.

- types: Good, Need, Deposit, Terrain, Role, Stands, Icon, BuildingKind, Mode, VehicleRole, VehicleKind, Rules, TechRules, DivisionRules, ProvinceRules, Outposts, WorldRules, LandRules, CityRules, Rank, TradeRules, RoadRules, RoadLevel, AiRules, Level, WarRules, Trim, Industry, Tier, Domain, Class, Guidance, Weapon, UnitKind, Names, Content, ModInfo
- functions: and, id, name, has_radar, emits, de_color, installed_mods, switch_mod, load, load_with, building
- uses: sim/advice, sim/autopilot, sim/crew, sim/diplomacy, sim/division, sim/firms, sim/govern, sim/ice, sim/maps, sim/market, sim/names, sim/network, sim/plans, sim/policy, sim/settings, sim/spies, sim/staff, sim/support, sim/taxes, sim/tech, sim/weather
- used by: game/bar, game/diplomacy, game/forces, game/hud, game/lab, game/menu, game/military, game/overlay, game/play, game/provinces, game/symbols, sim/advice, sim/air, sim/combat, sim/crew, sim/division, sim/economy, sim/firms, sim/game, sim/govern, sim/ice, sim/land, sim/market, sim/merge, sim/names, sim/network, sim/policy, sim/province, sim/scenario, sim/sense, sim/spies, sim/staff, sim/suggest, sim/taxes, sim/tech, sim/trade, sim/units, sim/war, sim/weather, sim/worldgen

## sim/crew (100 lines)

What crews learn: experience from fights and exercises, the small steps it brings, and the training that makes them a better class of unit.

- types: CrewRules, Crew
- functions: experience, crew_steps, crew, unit_upkeep, exercise, exercises, gain_experience
- uses: sim/content, sim/game, sim/units
- used by: sim/content

## sim/diplomacy (550 lines)

What nations are to each other: trade between them, treaties, embargoes and the steps that calm things down or stir them up.

- types: DiplomacyRules, Effect, Act, Treaty, Ledger, Side, Signed, Offer
- functions: harsh, name, side, book, has_treaty, treaties, embargo, trade_cut, tariff, may_enter, rest_parts, note, would_agree, can_act, act, decline, end_treaty, war_shocks, call_allies, run_diplomacy
- uses: sim/autopilot, sim/game, sim/market, sim/taxes
- used by: game/diplomacy, sim/advice, sim/autopilot, sim/content, sim/game, sim/market, sim/trade, sim/war

## sim/division (300 lines)

Divisions: presets of units that are raised, shown and sent as one.

- types: Preset, Division
- functions: face, ordinal, division, preset_cost, can_raise_division, raise_division, form_division, forget_divisions, name_division, save_preset, drop_preset, save_design, drop_design, short_name
- uses: sim/content, sim/game, sim/tech
- used by: game/lab, sim/content, sim/game, sim/names

## sim/economy (800 lines)

What cities make, use, build and pay.

- functions: price_at, price, run_cities, growth, tax_income, upkeep, output, upgrade_cost, building_site, site_for, keeper, find_building, building_by_id, add_building, remove, hand_over, city_rank, build, lay_foundation, quay, berth, best_harbour, upgrade, advance_building, a, capital
- uses: sim/content, sim/game, sim/market, sim/noise, sim/taxes, sim/tech, sim/units
- used by: game/play, sim/firms, sim/units, sim/war

## sim/firms (800 lines)

Private companies: what they own, how they earn and grow, and how a government taxes them, takes from them or sells to them.

- types: FirmRules, Trade, Firm, Books, Asset
- functions: profit, firm, earn, sales, eager_parts, eagerness, building_value, vehicle_price, firm_buildings, firm_vehicles, firm_worth, run_firms, wealth, firm_room, found_firm, wants_lab, lab_help, drop_firms, buy_price, take_back, find_buyer, privatise, new_vehicle
- uses: sim/content, sim/economy, sim/game, sim/market, sim/province, sim/taxes
- used by: game/firms, sim/advice, sim/content, sim/game, sim/support

## sim/game (1300 lines)

The state of a game, the commands that change it, and the clock.

- types: Game, Nation, Ledger, City, Building, Work, Upgrade, Rise, Lane, Track, Vehicle, Place, Cargo, Settlers, Front, Event, Tone, Payment, Command
- functions: running, total, work_speed, building, port, docks, housing, storage, doing, level, usable, other, new, with, day, apply, step, step_part, own_city, lane, own_lane, valid, pay, tell, new_id, settler_kind
- uses: sim/air, sim/combat, sim/content, sim/diplomacy, sim/division, sim/firms, sim/grid, sim/names, sim/noise, sim/plans, sim/policy, sim/province, sim/sense, sim/spies, sim/staff, sim/support, sim/taxes, sim/tech, sim/units, sim/war, sim/weather, sim/worldgen
- used by: game/advice, game/bar, game/diplomacy, game/firms, game/forces, game/government, game/hud, game/lab, game/menu, game/military, game/nation, game/overlay, game/plans, game/play, game/provinces, game/spies, game/symbols, sim/advice, sim/ai, sim/air, sim/autopilot, sim/combat, sim/crew, sim/diplomacy, sim/division, sim/economy, sim/firms, sim/govern, sim/ice, sim/land, sim/market, sim/merge, sim/names, sim/network, sim/plans, sim/policy, sim/province, sim/save, sim/scenario, sim/sense, sim/spies, sim/staff, sim/suggest, sim/support, sim/taxes, sim/tech, sim/trade, sim/units, sim/war, sim/weather

## sim/govern (300 lines)

How well a nation runs its provinces: its capital, its offices, and what a province puts first.

- types: GovernRules, Focus
- functions: focus_gain, province_shares, focus_push, rule_parts, run_rule, capital_cost, move_capital, lose_capital, wants_office, best_focus
- uses: sim/content, sim/game, sim/grid, sim/market, sim/policy, sim/province
- used by: sim/content

## sim/grid (300 lines)

The cell grid under every map.

- types: Shape, Grid
- functions: new, len, is_empty, is_globe, near, dist, nearest, uv, at_uv, within, lon_lat, from_lon_lat
- used by: game/map_gl, game/overlay, game/view, sim/ai, sim/combat, sim/game, sim/govern, sim/land, sim/maps, sim/market, sim/merge, sim/path, sim/plans, sim/plates, sim/policy, sim/province, sim/staff, sim/suggest, sim/trade, sim/weather, sim/worldgen

## sim/ice (150 lines)

Sea ice: where it closes the way for ships, and the channels that icebreakers keep open through it.

- types: IceRules
- functions: refresh_ice, is_frozen, has_channel, freezes, has_breakers, refresh_harbour_ice, break_harbour_ice, break_ice, icebound, ice_pace, near_ice
- uses: sim/content, sim/game, sim/units
- used by: sim/content

## sim/land (600 lines)

Claiming land, founding cities and drawing provinces.

- types: ExpandPlan
- functions: can_start, start, take_cell, claim_cost, plan_expansion, expand, land_settlers, advance_fronts, city_cost, can_found, found_city, taken_in, can_paint, paint, reset_province, refresh_borders
- uses: sim/content, sim/game, sim/grid, sim/province
- used by: game/play

## sim/lib (50 lines)

The dottedlines simulation.


## sim/maps (150 lines)

Map presets: a small TOML file, with an optional greyscale height image.

- types: MapFile
- functions: read, is_globe, spec
- uses: sim/grid, sim/worldgen
- used by: sim/content

## sim/market (400 lines)

What makes a city rich and content, how people travel, and what war does to trade. Every sum here is a list of causes, so the game can show them.

- types: MarketRules
- functions: total, jobs, employment, power_parts, mood_parts, crime_parts, run_market, travellers, war_cut, lane_share, open_air_routes, fly_out, let_out, border_way, link_neighbours, wants_airport
- uses: sim/content, sim/diplomacy, sim/game, sim/grid, sim/province
- used by: game/diplomacy, game/hud, game/provinces, sim/advice, sim/content, sim/diplomacy, sim/economy, sim/firms, sim/govern, sim/network, sim/spies, sim/support

## sim/merge (250 lines)

Two big neighbours growing together into one city.

- functions: can_merge, merge_partners, merge_cities, merge_neighbours, renumber
- uses: sim/content, sim/game, sim/grid, sim/units
- used by: game/play, sim/plans

## sim/names (250 lines)

Names for nations and cities. Each nation has a culture, and everything it founds is named from that culture's word parts.

- types: Culture, Identity
- functions: suggest, rivals, unit_name, rename_unit, city_name
- uses: sim/content, sim/division, sim/game, sim/noise
- used by: game/menu, sim/content, sim/game

## sim/network (200 lines)

The web of roads and rails: how well each city is connected, what that brings it, and the extra roads that turn single lines into a web.

- types: WebRules
- functions: links, link_parts, refresh_web, missing_link, own_way
- uses: sim/content, sim/game, sim/market
- used by: sim/content

## sim/noise (100 lines)

Gradient-free value noise and a small random number generator.

- types: Rng
- functions: new, next, f32, range, below, value, fbm, coast
- used by: sim/economy, sim/game, sim/names, sim/plates, sim/worldgen

## sim/path (100 lines)

Finding ways across the grid.

- types: Reach
- functions: path, explore, find
- uses: sim/grid

## sim/plans (550 lines)

Plans: things a nation has decided on but not started. Each one collects money and waits for its day, so nobody wins by clicking faster.

- types: PlanRules, When, By, Planned, Sketch
- functions: sketch, add_plan, has_plan, intend, change_plan, move_plan, drop_plan, start_plan, in_plans, run_plans, reserved, reserved_cells, renumber_plans
- uses: sim/game, sim/grid, sim/merge
- used by: game/advice, game/plans, game/provinces, sim/ai, sim/content, sim/game, sim/policy, sim/province, sim/staff

## sim/plates (450 lines)

The shape of a generated world: continents that broke apart, plates that push against each other, and the islands that this makes.

- functions: heights, islands
- uses: sim/grid, sim/noise, sim/worldgen
- used by: sim/worldgen

## sim/policy (700 lines)

The government that runs a nation by its priorities, and what provinces do to defend themselves.

- types: PolicyRules, Policy, Agenda, Post, Defence
- functions: share, usual, reacts, set_policy, run_governments, land_lean, defence_of, posts, run_defences, sea_posts, spread, guard_province, guards_here
- uses: sim/autopilot, sim/content, sim/game, sim/grid, sim/plans, sim/province, sim/sense, sim/units
- used by: game/government, game/military, sim/ai, sim/autopilot, sim/content, sim/game, sim/govern, sim/province, sim/war

## sim/province (600 lines)

Provinces: which cities share one, and plans that run them.

- types: Growth, Plan
- functions: active, push, seat_of, province_cities, province_size, can_share, share_province, split_province, leave_province, set_plan, plan_purse, run_provinces, next_harvest, next_mine_road, pick_deposit, wants_port, wants_industry, new_building, next_road, best_upgrade, need, next_claim
- uses: sim/content, sim/game, sim/grid, sim/plans, sim/policy
- used by: game/bar, game/government, game/provinces, sim/advice, sim/combat, sim/firms, sim/game, sim/govern, sim/land, sim/market, sim/policy, sim/war

## sim/save (50 lines)

Saving and loading.

- functions: to_bytes, from_bytes, can_load, save, load
- uses: sim/game

## sim/scenario (200 lines)

Ready-made situations, to try the war side without years of building.

- functions: start_skirmish
- uses: sim/content, sim/game, sim/units

## sim/sense (350 lines)

What each nation can see: sight, radar, sonar, listening and satellites.

- types: Contact
- functions: emits, clear_air, list_jammers, sense, sight
- uses: sim/combat, sim/content, sim/game, sim/units
- used by: game/symbols, sim/game, sim/policy, sim/units

## sim/settings (200 lines)

Custom rules: numbers of the data that players change when they start a game. See `data/settings.toml`.

- types: Settings, Preset, Setting
- functions: is_factor, apply, read_choices, write_choices
- used by: game/custom, game/menu, sim/content

## sim/spies (650 lines)

Espionage: networks in other nations, operations, and what nations think of each other when they find out.

- types: At, Aim, OpKind, SpyRules, Network, Mark, Operation, Agency
- functions: network, agency, trust, change_trust, shrink_network, fund_network, agency_cost, train_agency, operations_at_once, stealable, odds, can_operate, operate, call_off, run_spies, plan_spies
- uses: sim/autopilot, sim/content, sim/game, sim/market
- used by: game/spies, sim/content, sim/game

## sim/staff (900 lines)

The high command: areas of operation, and what units left to it do. Ships escort merchants and patrol sea routes, aircraft watch over them, troops guard key places, and in a war those that may attack set off.

- types: StaffRules, Branch, Stance, Area
- functions: of, new, area_of_city, area_of, area_seats, area_forces, area_coming, set_area, drop_area, assign_province, assign_units, sort_areas, watch_lanes, mark_danger, is_risky, merchants, guards_of, is_covered, charge_at_sea, guard_lane, is_commanded, run_staff, shortage, has_place, hand_over_units, release_units, convoy_goal, can_convoy, first_areas
- uses: sim/content, sim/game, sim/grid, sim/plans, sim/units
- used by: game/military, sim/content, sim/game, sim/war

## sim/suggest (250 lines)

Tips beyond a single city: bases, warships, technology, new cities and taxes.

- functions: wide_tips
- uses: sim/advice, sim/content, sim/game, sim/grid, sim/taxes, sim/tech, sim/units

## sim/support (300 lines)

What a government does for companies: grants for the trades it wants more of, tax breaks, money for one company, and new companies on order.

- types: SupportRules, Support, Fund
- functions: grant_room, grant, aid, pay_aid, eager_in, set_support, support_budget, stake_for, fund_firm, charter_price, charter, open_firm, run_support, trade_wish
- uses: sim/firms, sim/game, sim/market
- used by: game/firms, sim/content, sim/game

## sim/taxes (400 lines)

Taxes of the whole nation, what they do, and where they weigh too much.

- types: Base, Levy, TaxRules, Forecast, Load, Place
- functions: against, levy_on, levy_rate, set_levy, set_local, share_levies, dues, dues_take, tax_base, levy_income, tax_forecast, tax_places, steer_levies, private_work, custom, banking
- uses: sim/advice, sim/content, sim/game
- used by: game/firms, game/nation, sim/content, sim/diplomacy, sim/economy, sim/firms, sim/game, sim/suggest

## sim/tech (800 lines)

Technology: research, the parts units carry, and bringing new parts to units that are already out there.

- types: Branch, Tech, Model, Design, Project, First, Science, Bonus
- functions: new, bonus, has, fits, stat, science, year, standard, design_name, need_tech, tech_cost, way_to, research, drop_research, run_science, waits_for_money, capital, learn, begin_in, refresh_designs, slots, parts_for, assemble, model_with, fit, refit_cost, run_refits, refit, fitted
- uses: sim/autopilot, sim/content, sim/game, sim/units
- used by: game/diplomacy, game/lab, sim/content, sim/division, sim/economy, sim/game, sim/suggest, sim/trade

## sim/trade (900 lines)

Routes, and the vehicles that carry goods along them.

- functions: sea_way_from_port, open_sea_lanes, road_cost, road_cells, road_way, plan_road, build_road, road_upgrade_to, road_upgrade, worth_upgrade, upgrade_road, remove_road, vehicle_speed, connect_roads, route_via, supply_vehicles, move_vehicles
- uses: sim/content, sim/diplomacy, sim/game, sim/grid, sim/tech

## sim/units (1850 lines)

Units: raising, training, grouping, orders and movement.

- types: Unit, Host, Order, Behaviour, Fire, Movement, Radar, Mission, Throttle, Height, WhenLow, Job
- functions: unit, unit_index, kind_of, trim, own_unit, km_between, toward, support, can_raise, raise, wing, wing_price, wing_cost, lines, run_military, add_unit, is_supplied, outpost_reach, drill_cost, drill, group, behave, disband, order, spot_in, place_at, formation, pace, road_at, refresh_roads, way, can_host, host_pos, leave_host, nearest_host, move_units, follow, stand_down, resupply, use_judgement, fall_back, bury, route_of, military_bases
- uses: sim/content, sim/economy, sim/game, sim/sense
- used by: game/bar, game/forces, game/government, game/hud, game/military, game/overlay, game/play, game/symbols, sim/air, sim/combat, sim/crew, sim/economy, sim/game, sim/ice, sim/merge, sim/policy, sim/scenario, sim/sense, sim/staff, sim/suggest, sim/tech, sim/war

## sim/war (700 lines)

War and peace, and how computer nations arm themselves and fight.

- types: War
- functions: between, other, at_war, enemies, declare_war, join_war, offer_peace, send_home, seat, fall, strength, plan_wars, arm_step, army_share, is_weak, army_limit, goals, advance, run_missions
- uses: sim/autopilot, sim/content, sim/diplomacy, sim/economy, sim/game, sim/policy, sim/province, sim/staff, sim/units
- used by: game/diplomacy, sim/game

## sim/weather (400 lines)

Weather: systems that form where the climate allows, drift with the wind and change what units, trade and farms can do under them.

- types: On, Look, SkyKind, WeatherRules, Sky
- functions: force, power, temperature, place_of, sun, sunlight, local_hour, ice_on, snow, depth, sky_at, sky_effect, grounded_by, sky_title, first_weather, run_weather
- uses: sim/content, sim/game, sim/grid, sim/worldgen
- used by: sim/content, sim/game

## sim/worldgen (500 lines)

Building a world, either from moving plates or from a height image.

- types: MapSpec, Heights, World, Space
- functions: is_water, lat, is_coast, sea_at, km, generate, smooth, wind
- uses: sim/content, sim/grid, sim/noise, sim/plates
- used by: game/menu, sim/game, sim/maps, sim/plates, sim/weather

## Commands

Every change a player or computer nation can make (`sim/game`):

AddPlan, ChangePlan, MovePlan, DropPlan, StartPlan, PlansAtOnce, Start, Expand, FoundCity, Build, Remove, BuildRoad, UpgradeRoad, RemoveRoad, Upgrade, SetTax, SetSecurity, SetAuto, Diplomacy, Decline, EndTreaty, MoveCapital, RenameUnit, RenameCity, Paint, ResetProvince, SetPlan, ShareProvince, SplitProvince, Merge, RouteVia, OpenRoute, AutoRoads, SetPolicy, GuardProvince, SetLevy, SetOneRate, SetLocalTax, SetFirmTax, SetSupport, SupportBudget, FundFirm, Charter, TakeBack, SetArea, DropArea, SortAreas, AssignProvince, AssignUnits, Privatise, Raise, CancelRaise, Order, Behave, Drill, Group, PlaceRefuel, RemoveRefuel, Research, DropResearch, SetScience, SaveDesign, DropDesign, SavePreset, DropPreset, RaiseDivision, FormDivision, FundNetwork, TrainAgency, Operate, CallOff, NameDivision, Refit, Disband, DeclareWar, OfferPeace
