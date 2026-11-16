-- The clsid table after the engine's start on a game: the engine's classes and the ones the game's
-- class registrator adds, each with its number (its place in clsid order). Run by the C++ engine
-- and the Rust engine on the same game; the reports must be the same. It needs a game folder, so
-- `cargo test` does not run it.

local out = {}
local names = { "game_sv_single", "game_sv_deathmatch", "game_sv_team_deathmatch", "game_sv_artefact_hunt", "game_sv_capture_the_artefact", "game_cl_single", "game_cl_deathmatch", "game_cl_team_deathmatch", "game_cl_artefact_hunt", "game_cl_capture_the_artefact", "game_ui_single", "game_ui_deathmatch", "game_ui_team_deathmatch", "game_ui_artefact_hunt", "game_ui_capture_the_artefact", "actor", "flesh_group", "graph_point", "online_offline_group", "spectator", "flesh", "chimera", "dog_red", "stalker", "bloodsucker", "boar", "dog_black", "psy_dog", "psy_dog_phantom", "burer", "pseudo_gigant", "controller", "poltergeist", "zombie", "fracture", "snork", "cat", "tushkano", "phantom", "trader", "crow", "rat", "car", "helicopter", "art_mercury_ball", "art_black_drops", "art_needles", "art_bast_artefact", "art_gravi_black", "art_dummy", "art_zuda", "art_thorn", "art_faded_ball", "art_electric_ball", "art_rusty_hair", "art_galantine", "art_gravi", "artefact", "art_cta", "wpn_wmagaz", "wpn_wmaggl", "wpn_fn2000", "wpn_ak74", "wpn_lr300", "wpn_hpsa", "wpn_pm", "wpn_fort", "wpn_binocular", "wpn_shotgun", "wpn_svd", "wpn_svu", "wpn_rpg7", "wpn_val", "wpn_vintorez", "wpn_walther", "wpn_usp45", "wpn_groza", "wpn_knife", "wpn_bm16", "wpn_rg6", "wpn_ammo", "wpn_ammo_vog25", "wpn_ammo_og7b", "wpn_ammo_m209", "wpn_scope", "wpn_silencer", "wpn_grenade_launcher", "obj_bolt", "obj_medkit", "obj_bandage", "obj_antirad", "obj_food", "obj_bottle", "obj_explosive", "obj_document", "obj_attachable", "equ_scientific", "equ_stalker", "equ_military", "equ_exo", "helmet", "equ_backpack", "wpn_grenade_f1", "wpn_grenade_rgd5", "wpn_grenade_rpg7", "wpn_grenade_fake", "mp_players_bag", "zone", "zone_mosquito_bald", "zone_mincer", "zone_acid_fog", "zone_galantine", "zone_radioactive", "zone_bfuzz", "zone_rusty_hair", "zone_dead", "level_changer", "script_zone", "smart_zone", "team_base_zone", "torrid_zone", "space_restrictor", "ameba_zone", "nogravity_zone", "zone_campfire", "device_detector_simple", "device_detector_advanced", "device_detector_elite", "device_detector_scientific", "device_torch", "device_pda", "device_flare", "projector", "wpn_stat_mgun", "hanging_lamp", "obj_physic", "script_object", "obj_breakable", "obj_climable", "obj_phskeleton", "obj_phys_destroyable", "obj_holder_ent", "inventory_box", "smart_cover", "script_stalker", "script_actor", "smart_terrain", "online_offline_group_s", "script_zone", "script_restr", "level_changer_s", "se_zone_anom", "wpn_ak74_s", "art_s", "script_heli", "script_phys", "script_trader", "inventory_box_s", "no_such_class", "smart_cover_s", "bloodsucker_s", "hlamp_s", "equ_stalker_s", "obj_food_s", "anomaly_field_s", "zone_bfuzz_s", "detector_elite_s", "wpn_grenade_f1_s", "helmet", "main_menu" }
for _, name in ipairs(names) do
    local ok, value = pcall(function() return clsid[name] end)
    out[#out + 1] = name .. " = " .. (ok and tostring(value) or (tostring(value):gsub("^[^\n]-:%d+: ", "")))
end
out[#out + 1] = "type: " .. type(clsid) .. " " .. type(object_factory)
local ini = system_ini()
out[#out + 1] = "r_clsid: " .. tostring(ini:r_clsid("actor", "class")) .. " " .. tostring(clsid.actor)

local path = os.getenv("NOOLITH_LUA_REPORT")
if path then
    local file = assert(io.open(path, "wb"))
    file:write(table.concat(out, "\n"), "\n")
    file:close()
end
return table.concat(out, "\n") .. "\n"
