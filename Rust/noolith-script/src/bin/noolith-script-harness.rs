//! The script harness in Rust, the port of `Converter/ScriptHarness/main.cpp`.
//! It runs a converted game's scripts the way the game drives the script
//! engine: the engine's start, a new game, the actor's object, then frames of
//! the actor and the A-Life simulation. It reports what the C++ harness
//! reports, in its words, so that the two can be compared line by line.
//!
//!     noolith-script-harness <game folder> <level> [seconds] [options]
//!
//! - `--at <object>`: start the actor where a server object is
//!   (`alife():object(name)`).
//! - `--talk`: try a talk with every living person on the level.
//! - `--tips`: the tip under the crosshair for every person, body and box on
//!   the level.
//! - `--search`: search every body on the level: what it holds, and one thing
//!   taken and given back.
//! - `--trade`: trade with every living person on the level who will: stock,
//!   prices, a sale and a purchase.
//! - `--sequence <name>`: play a sequence of game_tutorials.xml to its end
//!   (repeatable).
//! - `--upgrades <item>`: install every upgrade an item can take (repeatable).
//! - `--stub-marshal`: a stand-in for Anomaly's built-in marshal library, which
//!   fails when used.
//! - `--assume-sounds`: take a sound set the data hasn't got as present (its
//!   first file).
//! - `--quiet`: only errors and the summary.
//! - `--seed <number>`: seed the scripts' `math.random` with it once the engine
//!   has started.
//! - `--new-game-lua <code>`: run Lua as soon as the new game is made, and
//!   print what it returns.
//! - `--lua <code>`: run Lua at the end, and print what it returns.

#![forbid(unsafe_code)]

#[cfg(has_luajit)]
mod harness {
    use noolith_data::ui::hud::HudExt;
    use noolith_script::engine::{DiskHost, FrameInfo, FsDirEntry, FsMetadata};
    use noolith_script::game_object::ObjectSpawn;
    use noolith_script::{Engine, Host, LogLevel};
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;
    use std::rc::Rc;

    /// What the harness counts of the log.
    #[derive(Default)]
    struct Counts {
        errors: Cell<u32>,
        warnings: Cell<u32>,
        /// Each different error and warning, with how often it came.
        seen: RefCell<BTreeMap<String, u32>>,
    }

    /// The harness's host: the disk host's files and clock, with the log printed
    /// (each different error and warning once).
    struct HarnessHost {
        disk: DiskHost,
        quiet: bool,
        counts: Rc<Counts>,
        console_saves: Rc<RefCell<Vec<String>>>,
    }

    /// Returns the first 160 bytes of a text, cut at a character.
    fn key_of(text: &str) -> String {
        let mut end = text.len().min(160);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text[..end].to_string()
    }

    impl Host for HarnessHost {
        fn log(&self, level: LogLevel, text: &str) {
            match level {
                LogLevel::Error => {
                    self.counts.errors.set(self.counts.errors.get() + 1);
                    let mut seen = self.counts.seen.borrow_mut();
                    let count = seen.entry(key_of(text)).or_insert(0);
                    *count += 1;
                    if *count == 1 {
                        println!("ERROR {text}");
                    }
                }
                LogLevel::Warning => {
                    self.counts.warnings.set(self.counts.warnings.get() + 1);
                    let mut seen = self.counts.seen.borrow_mut();
                    let count = seen.entry(format!("W {}", key_of(text))).or_insert(0);
                    *count += 1;
                    if *count == 1 && !self.quiet {
                        println!("warn  {text}");
                    }
                }
                LogLevel::Detail => {}
                _ => {
                    if !self.quiet {
                        println!("      {text}");
                    }
                }
            }
        }
        fn read_file(&self, path: &str) -> Option<Vec<u8>> {
            self.disk.read_file(path)
        }
        fn list_files(&self, folder: &str, mask: &str) -> Vec<String> {
            self.disk.list_files(folder, mask)
        }
        fn file_exists(&self, path: &str) -> bool {
            self.disk.file_exists(path)
        }
        fn appdata_dir(&self) -> String {
            self.disk.appdata_dir()
        }
        fn fs_metadata(&self, path: &str) -> Option<FsMetadata> {
            self.disk.fs_metadata(path)
        }
        fn fs_read_dir(&self, path: &str) -> Result<Vec<FsDirEntry>, String> {
            self.disk.fs_read_dir(path)
        }
        fn fs_mkdir(&self, path: &str) -> Result<(), String> {
            self.disk.fs_mkdir(path)
        }
        fn fs_rmdir(&self, path: &str) -> Result<(), String> {
            self.disk.fs_rmdir(path)
        }
        fn fs_touch(
            &self,
            path: &str,
            atime: Option<u64>,
            mtime: Option<u64>,
        ) -> Result<(), String> {
            self.disk.fs_touch(path, atime, mtime)
        }
        fn write_file_bytes(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
            self.disk.write_file_bytes(path, bytes)
        }
        fn time_global(&self) -> u32 {
            self.disk.time_global()
        }
        fn game_time(&self) -> u64 {
            self.disk.game_time()
        }
        fn change_game_time(&self, days: u32, hours: u32, minutes: u32) {
            self.disk.change_game_time(days, hours, minutes);
        }
        fn time_factor(&self) -> f32 {
            self.disk.time_factor()
        }
        fn set_time_factor(&self, factor: f32) {
            self.disk.set_time_factor(factor);
        }
        fn sound_volume(&self) -> f32 {
            self.disk.sound_volume()
        }
        fn set_sound_volume(&self, volume: f32) {
            self.disk.set_sound_volume(volume);
        }
        fn torch_enabled(&self) -> bool {
            self.disk.torch_enabled()
        }
        fn set_torch_enabled(&self, enabled: bool) {
            self.disk.set_torch_enabled(enabled);
        }
        fn set_weather(&self, name: &str, now: bool) -> bool {
            self.disk.set_weather(name, now)
        }
        fn weather_name(&self) -> String {
            self.disk.weather_name()
        }
        fn set_weather_fx(&self, name: &str, from_time: f32) -> bool {
            self.disk.set_weather_fx(name, from_time)
        }
        fn stop_weather_fx(&self) {
            self.disk.stop_weather_fx();
        }
        fn is_wfx_playing(&self) -> bool {
            self.disk.is_wfx_playing()
        }
        fn set_actor_position(&self, position: [f32; 3]) {
            self.disk.set_actor_position(position);
        }
        fn set_actor_direction(&self, heading: f32) {
            self.disk.set_actor_direction(heading);
        }
        fn execute_console(&self, command: &str) -> bool {
            if let Some(rest) = command.trim().strip_prefix("save ") {
                self.console_saves
                    .borrow_mut()
                    .push(rest.trim().to_string());
                return true;
            }
            false
        }
        fn frame(&self) -> FrameInfo {
            FrameInfo {
                delta_seconds: 0.033,
                delta_ms: 33,
                ..FrameInfo::default()
            }
        }
    }

    /// Writes a number as C++'s stream writes a float: six significant digits, with
    /// no trailing zeros.
    fn g(value: f64) -> String {
        if value == 0.0 {
            return "0".to_string();
        }
        let exponent = value.abs().log10().floor() as i32;
        let scientific = format!("{value:.5e}");
        // The rounding may have carried into the next power of ten.
        let exponent = scientific
            .split('e')
            .nth(1)
            .and_then(|e| e.parse::<i32>().ok())
            .unwrap_or(exponent);
        if !(-5..6).contains(&exponent) {
            let (mantissa, _) = scientific.split_once('e').unwrap_or((&scientific, ""));
            let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
            return format!(
                "{mantissa}e{}{:02}",
                if exponent < 0 { '-' } else { '+' },
                exponent.abs()
            );
        }
        let fixed = format!("{value:.*}", (5 - exponent).max(0) as usize);
        if fixed.contains('.') {
            fixed
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_string()
        } else {
            fixed
        }
    }

    fn run_lua(engine: &Engine, code: &str) {
        let result = engine.run_string(code);
        println!("lua> {code}");
        match result {
            Ok(results) => {
                for r in results {
                    println!("  {r}");
                }
            }
            Err(error) => println!("  error: {error}"),
        }
    }

    pub fn main() -> i32 {
        let args: Vec<String> = std::env::args().collect();
        if args.len() < 3 {
            eprintln!(
                "noolith-script-harness <converted game folder> <level> [seconds] [--at object] [--talk] [--assume-sounds] [--stub-marshal] [--quiet] [--sequence name] [--upgrades item] [--seed number] [--new-game-lua code]... [--lua code]..."
            );
            return 2;
        }
        let (data_dir, level) = (args[1].clone(), args[2].clone());
        // The seconds are the third argument, unless it is an option.
        let seconds = args
            .get(3)
            .filter(|a| !a.starts_with('-'))
            .map_or(10.0, |a| noolith_data::text::atof(a));
        let (mut lua, mut new_game_lua, mut frame_lua, mut seed) =
            (Vec::new(), Vec::new(), Vec::<(i32, String)>::new(), None);
        let disk = DiskHost::default();
        let (mut quiet, mut talk, mut search, mut trade, mut mechanic, mut tips, mut stub_marshal) =
            (false, false, false, false, false, false, false);
        let (mut sequences, mut upgrade_items, mut at_object) =
            (Vec::new(), Vec::new(), String::new());
        let (mut save_to, mut load_from) = (String::new(), String::new());
        let mut i = 3;
        while i < args.len() {
            let a = args[i].as_str();
            match a {
                "--assume-sounds" => disk.assume_sounds.set(true),
                "--quiet" => quiet = true,
                "--talk" => talk = true,
                "--search" => search = true,
                "--tips" => tips = true,
                "--trade" => trade = true,
                "--mechanic" => mechanic = true,
                "--stub-marshal" => stub_marshal = true,
                "--at" if i + 1 < args.len() => {
                    i += 1;
                    at_object = args[i].clone();
                }
                "--save-to" if i + 1 < args.len() => {
                    i += 1;
                    save_to = args[i].clone();
                }
                "--load-from" if i + 1 < args.len() => {
                    i += 1;
                    load_from = args[i].clone();
                }
                "--upgrades" if i + 1 < args.len() => {
                    i += 1;
                    upgrade_items.push(args[i].clone());
                }
                "--sequence" if i + 1 < args.len() => {
                    i += 1;
                    sequences.push(args[i].clone());
                }
                "--lua" if i + 1 < args.len() => {
                    i += 1;
                    lua.push(args[i].clone());
                }
                "--new-game-lua" if i + 1 < args.len() => {
                    i += 1;
                    new_game_lua.push(args[i].clone());
                }
                "--frame-lua" if i + 1 < args.len() => {
                    i += 1;
                    if let Some((f, code)) = args[i].split_once(':') {
                        frame_lua.push((noolith_data::text::strtol(f).0, code.to_string()));
                    }
                }
                "--seed" if i + 1 < args.len() => {
                    i += 1;
                    seed = Some(args[i].clone());
                }
                _ => {}
            }
            i += 1;
        }
        let started_at = std::time::Instant::now();
        let elapsed = || g(started_at.elapsed().as_secs_f64());

        let (clock, time_of_day, assumed, teleported_pos, teleported_heading) = (
            disk.time_ms.clone(),
            disk.time_of_day.clone(),
            disk.assumed.clone(),
            disk.teleported_pos.clone(),
            disk.teleported_heading.clone(),
        );
        let assume_sounds = disk.assume_sounds.get();
        let counts = Rc::new(Counts::default());
        let console_saves = Rc::new(RefCell::new(Vec::new()));
        let mut loaded_save = noolith_data::saved_game::SavedGame::default();
        if !load_from.is_empty() {
            if !loaded_save.read(std::path::Path::new(&load_from)) {
                eprintln!("can't read saved game {load_from}");
                return 2;
            }
            disk.time_of_day.set(loaded_save.time_of_day as f32);
            let start_ms = noolith_script::game_time::generate_time(2012, 6, 1, 0, 0, 0, 0);
            if loaded_save.game_time > start_ms {
                disk.days
                    .set(((loaded_save.game_time - start_ms) / 86_400_000) as u32);
            }
        }
        disk.set_roots(&data_dir, &format!("{data_dir}/appdata"));
        let host = HarnessHost {
            disk,
            quiet,
            counts: counts.clone(),
            console_saves: console_saves.clone(),
        };
        let mut engine = Engine::new(Box::new(host), &data_dir);
        // The player as the persistent game makes them (`MakeNewActor`).
        let catalogue = Rc::new(noolith_data::game::items::ItemCatalogue::new(Some(
            Rc::new(engine.system_ini().borrow().clone()),
        )));
        let actor = Rc::new(RefCell::new(noolith_data::game::actor::Actor::default()));
        {
            let read = |path: &str| {
                engine
                    .host()
                    .read_file(&format!(
                        "{}/{}",
                        engine.config_dir(),
                        path.replace('\\', "/")
                    ))
                    .map(|bytes| noolith_data::text::from_game_bytes(&bytes))
            };
            actor.borrow_mut().new_game(&catalogue, Some(&read));
            if !load_from.is_empty() && !loaded_save.actor.is_empty() {
                actor.borrow_mut().from_json(&loaded_save.actor, &catalogue);
            }
        }
        // `marshal` is now built into `Engine`; `--stub-marshal` is kept as a CLI no-op.
        let _ = stub_marshal;
        let started = engine.start();
        println!(
            "== start: {} ({} s)",
            if started { "ok" } else { "with errors" },
            elapsed()
        );
        engine.set_game_actor(Some(actor.clone()));
        let active_level = if !load_from.is_empty() && !loaded_save.level.is_empty() {
            loaded_save.level.clone()
        } else {
            level.clone()
        };
        engine.set_level_name(&active_level);
        if !load_from.is_empty() {
            engine.set_game_difficulty(loaded_save.difficulty);
        }
        if let Some(seed) = &seed
            && let Err(error) = engine.run_string(&format!(
                "math.randomseed({})",
                noolith_data::text::strtoul(seed)
            ))
        {
            println!("--seed: {error}");
        }
        let game = if !load_from.is_empty() && !loaded_save.engine.is_empty() {
            engine.load_saved_game(&loaded_save.engine)
        } else {
            engine.start_game()
        };
        println!(
            "== {}: {} ({} s)",
            if load_from.is_empty() {
                "new game"
            } else {
                "load game"
            },
            game.as_ref()
                .map_or_else(|error| format!("failed: {error}"), |()| "ok".to_string()),
            elapsed()
        );
        for code in &new_game_lua {
            run_lua(&engine, code);
        }

        // The actor where the game puts it.
        let mut spawn = ObjectSpawn {
            id: 0,
            name: "actor".to_string(),
            section: "actor".to_string(),
            ..ObjectSpawn::default()
        };
        match engine
            .run_string("local a = alife():actor() local p = a.position return p.x, p.y, p.z")
        {
            Ok(position) if position.len() == 3 => {
                for (k, text) in position.iter().enumerate() {
                    spawn.position[k] = noolith_data::text::atof(text) as f32;
                }
            }
            Ok(_) => println!("actor position: "),
            Err(error) => println!("actor position: {error}"),
        }
        if !at_object.is_empty() {
            match engine.run_string(&format!(
                "local o = alife():object('{at_object}') local p = o.position return p.x, p.y, p.z"
            )) {
                Ok(position) if position.len() == 3 => {
                    for (k, text) in position.iter().enumerate() {
                        spawn.position[k] = noolith_data::text::atof(text) as f32;
                    }
                }
                Ok(_) => println!("--at {at_object}: "),
                Err(error) => println!("--at {at_object}: {error}"),
            }
        }
        spawn.direction = [0.0, 0.0, 1.0];
        println!(
            "== actor at {} {} {}",
            g(f64::from(spawn.position[0])),
            g(f64::from(spawn.position[1])),
            g(f64::from(spawn.position[2]))
        );
        let (mut position, mut direction) = (spawn.position, spawn.direction);
        let mut actor_object = engine.spawn_object(spawn);
        println!(
            "== actor object: {}",
            if actor_object.is_some() {
                "made"
            } else {
                "refused"
            }
        );

        let dt = 33u32;
        let frames = (seconds * 1000.0 / f64::from(dt)) as i32;
        let (mut online, mut offline) = (0, 0);
        for frame_idx in 0..frames {
            clock.set(clock.get() + dt);
            time_of_day.set(time_of_day.get() + dt as f32 / 1000.0 * 10.0);
            for (at_frame, code) in &frame_lua {
                if *at_frame == frame_idx {
                    run_lua(&engine, code);
                }
            }
            if let Some(p) = teleported_pos.take() {
                position = p;
            }
            if let Some(h) = teleported_heading.take() {
                direction = [-h.sin(), 0.0, h.cos()];
            }
            if let Some(actor) = &actor_object {
                engine.update_object(actor, dt, position, direction);
            }
            if let Some(p) = teleported_pos.take() {
                position = p;
            }
            if let Some(h) = teleported_heading.take() {
                direction = [-h.sin(), 0.0, h.cos()];
            }
            engine.update_alife(dt);
            if let Some(p) = teleported_pos.take() {
                position = p;
            }
            if let Some(h) = teleported_heading.take() {
                direction = [-h.sin(), 0.0, h.cos()];
            }
            engine.update_post_effectors(dt as f32 / 1000.0);
            if let Some(change) = engine.take_level_change() {
                let from_level = engine.level_name();
                actor_object = engine.change_level(&change);
                position = change.position;
                let h = change.angles[1];
                direction = [-h.sin(), 0.0, h.cos()];
                teleported_pos.set(None);
                teleported_heading.set(None);
                println!(
                    "== level change: {} -> {} ({} {} {})",
                    from_level,
                    change.dest_level,
                    g(f64::from(position[0])),
                    g(f64::from(position[1])),
                    g(f64::from(position[2]))
                );
            }
            for s in engine.alife_switches.borrow_mut().drain(..) {
                if s.online {
                    online += 1;
                } else {
                    offline += 1;
                }
            }
        }
        println!(
            "== {frames} frames ({} s of game), {online} came online, {offline} went offline ({} s)",
            g(seconds),
            elapsed()
        );
        println!("== {}", engine.describe_alife());

        print!("== tasks:");
        for task in engine.tasks().tasks() {
            let t = task.borrow();
            print!(" {}({})", t.id, t.root.state.0 as i32);
        }
        let news = engine.news().borrow().all().to_vec();
        print!("\n== news: {}", news.len());
        for n in &news {
            print!(
                " [{}: {}]",
                n.caption,
                n.text.chars().take(40).collect::<String>()
            );
        }
        println!();

        if talk {
            // Every person on the level the actor can talk to, and their first questions.
            let listed = engine.run_string("local t = {} for id = 1, 65534 do local o = level.object_by_id(id) if o and IsStalker(o) and o:alive() and o:id() ~= 0 then t[#t+1] = tostring(id) end end return table.concat(t, ',')");
            let (mut people, mut talks) = (0, 0);
            match &listed {
                Err(error) => println!("  listing people: {error}"),
                Ok(ids) if ids.is_empty() => println!("  listing people: "),
                Ok(ids) => {
                    for id in ids[0].split(',').filter(|id| !id.is_empty()) {
                        people += 1;
                        if engine.start_talk(id.parse::<u16>().unwrap_or(0)) {
                            talks += 1;
                            engine.talk_update();
                            let name = engine
                                .run_string(&format!("return level.object_by_id({id}):name()"))
                                .ok()
                                .and_then(|names| names.into_iter().next());
                            println!(
                                "  talk {}: {} questions",
                                name.unwrap_or_else(|| id.to_string()),
                                engine.talk_questions().len()
                            );
                            engine.stop_talk();
                        }
                    }
                }
            }
            println!("== talk: {talks} of {people} people on the level");
        }

        if tips {
            // What the HUD would say under the crosshair for every object of the simulation
            // on the level.
            let ids = engine.run_string("local t = {} for id = 1, 65534 do if level.object_by_id(id) then t[#t+1] = tostring(id) end end return table.concat(t, ',')").ok().and_then(|ids| ids.into_iter().next()).unwrap_or_default();
            engine.set_game_ui_active(true);
            let mut counts: BTreeMap<String, u32> = BTreeMap::new();
            for id in ids.split(',').filter(|id| !id.is_empty()) {
                let tip = engine.use_tip_of(id.parse::<u16>().unwrap_or(0));
                if !tip.is_empty() {
                    *counts.entry(tip).or_insert(0) += 1;
                }
            }
            let hud = if engine.has_game_ui() {
                engine.game_ui().get_hud()
            } else {
                None
            };
            for (tip, count) in &counts {
                if let Some(hud) = &hud {
                    hud.set_use_tip(tip);
                }
                let text = engine
                    .ui_context()
                    .borrow()
                    .strings
                    .translate(tip)
                    .replace('\n', "|");
                let shown = hud.as_ref().is_some_and(|hud| hud.use_tip() == *tip);
                println!(
                    "  tip {tip} x{count}: \"{text}\"{}",
                    if shown { "" } else { " (no HUD)" }
                );
            }
            if let Some(hud) = &hud {
                hud.set_use_tip("");
            }
            engine.set_game_ui_active(false);
            println!("== tips: {} kinds", counts.len());
        }

        if search {
            // Every dead person on the level, searched as the use key would search them.
            // The game's UI is on, so the search window is opened from the game's own
            // actor_menu.xml.
            let listed = engine.run_string("local t = {} for id = 1, 65534 do local o = level.object_by_id(id) if o and IsStalker(o) and not o:alive() then t[#t+1] = tostring(id) end end return table.concat(t, ',')");
            let ids = match listed {
                Ok(ids) if !ids.is_empty() => ids[0].clone(),
                Ok(_) => {
                    println!("  listing bodies: ");
                    String::new()
                }
                Err(error) => {
                    println!("  listing bodies: {error}");
                    String::new()
                }
            };
            engine.set_game_ui_active(true);
            let (mut bodies, mut searched) = (0, 0);
            for id in ids.split(',').filter(|id| !id.is_empty()) {
                bodies += 1;
                if !engine.start_search(id.parse::<u16>().unwrap_or(0)) {
                    continue;
                }
                searched += 1;
                let Some(body) = engine.search() else {
                    continue;
                };
                let things = body.items();
                let mut weight = 0.0f32;
                let mut list = String::new();
                for thing in &things {
                    weight += thing.borrow().weight();
                    list += &format!(" {}", thing.borrow().section);
                }
                let window = engine.has_game_ui() && engine.game_ui().is_search_shown();
                println!(
                    "  body {} ({}, {}): {} things, {} kg, window {}:{list}",
                    body.name(),
                    body.community(),
                    body.icon(),
                    things.len(),
                    g(f64::from(weight)),
                    if window { "open" } else { "not open" }
                );
                if let Some(first) = things.first() {
                    let section = first.borrow().section.clone();
                    let had = actor.borrow().inventory.count();
                    body.take(first);
                    let (after_take, left) = (actor.borrow().inventory.count(), body.items().len());
                    let mine = actor
                        .borrow()
                        .inventory
                        .all()
                        .into_iter()
                        .rfind(|i| i.borrow().section == section);
                    let gave = mine.is_some_and(|mine| body.give(&mine));
                    println!(
                        "    took {section}: the actor {had} -> {after_take}, the body {} -> {left}; gave it back: {}, the actor {}, the body {}",
                        things.len(),
                        if gave { "yes" } else { "no" },
                        actor.borrow().inventory.count(),
                        body.items().len()
                    );
                }
                engine.stop_search();
            }
            engine.set_game_ui_active(false);
            println!("== search: {searched} of {bodies} bodies on the level");
        }

        if trade {
            // Every living person who trades: what they offer and for how much, and what
            // they'd pay for the actor's things. Then one sale and one purchase through the
            // trade window's own deal.
            let ids = engine
                .run_string(concat!(
                    "local t = {} for id = 1, 65534 do local o = level.object_by_id(id) if o and IsStalker(o) and o:alive() then t[#t+1] = tostring(id) end end ",
                    "local a = alife() local me = a and a:actor() ",
                    "local ok, trader = pcall(function() return clsid.script_trader end) ",
                    "if me and ok then for id = 1, 65534 do local s = a:object(id) if s and s:clsid() == trader ",
                    "and game_graph():vertex(s.m_game_vertex_id):level_id() == game_graph():vertex(me.m_game_vertex_id):level_id() then t[#t+1] = tostring(id) end end end ",
                    "return table.concat(t, ',')"
                ))
                .ok()
                .and_then(|ids| ids.into_iter().next())
                .unwrap_or_default();
            engine.set_game_ui_active(true);
            let (mut people, mut traders) = (0, 0);
            for id in ids.split(',').filter(|id| !id.is_empty()) {
                people += 1;
                if !engine.start_trade(id.parse::<u16>().unwrap_or(0)) {
                    continue;
                }
                let Some(partner) = engine.trade() else {
                    continue;
                };
                let mut stock = partner.items();
                let mut buys = 0;
                let mut to_sell = None;
                for i in actor.borrow().inventory.all() {
                    if partner.buys(&i) && partner.price(&i, true) > 0 {
                        buys += 1;
                        if to_sell.is_none()
                            && i.borrow().place == noolith_data::game::actor::Place::Ruck
                        {
                            to_sell = Some(i);
                        }
                    }
                }
                if stock.is_empty() && buys == 0 {
                    engine.stop_trade();
                    continue;
                }
                traders += 1;
                let window = engine.has_game_ui() && engine.game_ui().is_trade_shown();
                println!(
                    "  trader {} ({}): money {}, {} things for sale, carries {} of {} kg, buys {buys} of the actor's {} things, window {}",
                    partner.name(),
                    partner.community(),
                    partner.money(),
                    stock.len(),
                    g(f64::from(partner.weight())),
                    g(f64::from(partner.max_weight())),
                    actor.borrow().inventory.count(),
                    if window { "open" } else { "not open" }
                );
                let sample: String = stock
                    .iter()
                    .take(5)
                    .map(|i| format!(" {}={}", i.borrow().section, partner.price(i, false)))
                    .collect();
                if !sample.is_empty() {
                    println!("    asks:{sample}");
                }
                if let Some(to_sell) = to_sell {
                    let section = to_sell.borrow().section.clone();
                    let (price, before) = (partner.price(&to_sell, true), actor.borrow().money);
                    let had = actor.borrow().inventory.count();
                    partner.perform(&[to_sell], &[], price, 0);
                    println!(
                        "    sold {section} for {price}: money {before} -> {}, things {had} -> {}, theirs {}",
                        actor.borrow().money,
                        actor.borrow().inventory.count(),
                        partner.money()
                    );
                }
                stock = partner.items();
                let mut to_buy: Option<noolith_data::game::actor::ItemRef> = None;
                for i in &stock {
                    let price = partner.price(i, false);
                    if price > 0
                        && price <= actor.borrow().money
                        && to_buy
                            .as_ref()
                            .is_none_or(|b| price < partner.price(b, false))
                    {
                        to_buy = Some(i.clone());
                    }
                }
                if let Some(to_buy) = to_buy {
                    let section = to_buy.borrow().section.clone();
                    let (price, before) = (partner.price(&to_buy, false), actor.borrow().money);
                    let had = actor.borrow().inventory.count();
                    partner.perform(&[], &[to_buy], 0, price);
                    println!(
                        "    bought {section} for {price}: money {before} -> {}, things {had} -> {}, their stock {} -> {}",
                        actor.borrow().money,
                        actor.borrow().inventory.count(),
                        stock.len(),
                        partner.items().len()
                    );
                }
                engine.stop_trade();
            }
            engine.set_game_ui_active(false);
            println!("== trade: {traders} of {people} people on the level trade");
        }

        if mechanic {
            let ids = engine
                .run_string("local t = {} for id = 1, 65534 do local o = level.object_by_id(id) if o and IsStalker(o) and o:alive() and o:id() ~= 0 then t[#t+1] = tostring(id) end end return table.concat(t, ',')")
                .ok()
                .and_then(|ids| ids.into_iter().next())
                .unwrap_or_default();
            engine.set_game_ui_active(true);
            let mut mechanics = 0;
            for id_str in ids.split(',').filter(|s| !s.is_empty()) {
                let id = id_str.parse::<u16>().unwrap_or(0);
                if !engine.is_mechanic(id) || !engine.start_upgrade(id) {
                    continue;
                }
                let Some(partner) = engine.upgrade() else {
                    continue;
                };
                mechanics += 1;
                let window = engine.has_game_ui() && engine.game_ui().is_upgrade_shown();
                if actor.borrow().money < 15000 {
                    actor.borrow_mut().money = 15000;
                }
                let items = actor.borrow().inventory.all();
                let upgradable: Vec<_> = items
                    .iter()
                    .filter(|it| partner.can_upgrade(it))
                    .cloned()
                    .collect();
                println!(
                    "  mechanic {} ({}): window {}, upgrades {} of {} items",
                    partner.name(),
                    partner.community(),
                    if window { "open" } else { "not open" },
                    upgradable.len(),
                    items.len()
                );
                let mut did_repair = false;
                let mut did_upgrade = false;
                for target in &upgradable {
                    if !did_repair {
                        target.borrow_mut().condition = 0.85;
                        engine.sync_actor_inventory();
                        if partner.can_repair(target).0 {
                            let money_before = actor.borrow().money;
                            let repaired = partner.repair(target);
                            println!(
                                "    repaired {}: {} (cond {}, money {money_before} -> {})",
                                target.borrow().section,
                                repaired,
                                g(f64::from(target.borrow().condition)),
                                actor.borrow().money
                            );
                            did_repair = repaired;
                        }
                    }
                    if !did_upgrade {
                        let slots = partner.upgrades_of(target);
                        if let Some(slot) = slots
                            .iter()
                            .find(|u| u.state == noolith_data::game::upgrades::UpgradeResult::Ok)
                        {
                            let money_before = actor.borrow().money;
                            let ok = partner.install_upgrade(target, &slot.id);
                            println!(
                                "    installed {} on {}: {} (upgrades={}, money {money_before} -> {})",
                                slot.id,
                                target.borrow().section,
                                ok,
                                target.borrow().upgrades.len(),
                                actor.borrow().money
                            );
                            did_upgrade = ok;
                        }
                    }
                }
                engine.stop_upgrade();
            }
            engine.set_game_ui_active(false);
            println!("== mechanic: {mechanics} technicians tested");
        }

        for item in &upgrade_items {
            let system = Rc::new(engine.system_ini().borrow().clone());
            let mut manager = noolith_data::game::upgrades::UpgradeManager::new(system.clone());
            let all: Vec<String> = manager
                .upgrades_of(item)
                .iter()
                .map(|u| u.id.clone())
                .collect();
            println!(
                "== upgrades of {item}: scheme {}, {} upgrades",
                manager.scheme(item),
                all.len()
            );
            // Installs whatever can be, round after round. Every upgrade is made known, and
            // the scripts' preconditions are left out.
            let mut installed = Vec::new();
            manager.init_install(item, &mut installed);
            let came = installed.len();
            for u in &all {
                manager.make_known(u);
            }
            let mut more = true;
            while more {
                more = false;
                for u in &all {
                    more = manager.install(item, &mut installed, u, false) || more;
                }
            }
            print!(
                "  comes with {came}, {} installed in the end;",
                installed.len()
            );
            for line in [
                "cost",
                "inv_weight",
                "cam_dispersion",
                "fire_dispersion_base",
                "rpm",
                "ammo_mag_size",
            ] {
                if system.line_exist(item, line) {
                    print!(
                        " {line} {} -> {};",
                        g(f64::from(manager.value(item, &[], line, 0.0))),
                        g(f64::from(manager.value(item, &installed, line, 0.0)))
                    );
                }
            }
            println!();
        }

        for sequence in &sequences {
            // A sequence played to its end with no key pressed, a tenth of a second a
            // frame, with its items as they change. Items waiting for a key get Enter after
            // a minute.
            let mut clock = 1000u32;
            if !engine.start_tutorial(sequence) {
                println!("== sequence {sequence}: not in game_tutorials.xml");
                continue;
            }
            let (mut left, mut item_since) = (0usize, clock);
            let (mut items, mut films, mut keys) = (0, 0, 0);
            let mut film = String::new();
            while engine.has_active_tutorial() && clock < 3600 * 1000 {
                engine.ui_frame(clock);
                let Some((items_left, playing)) = engine.tutorial_progress() else {
                    break;
                };
                if items_left != left {
                    left = items_left;
                    item_since = clock;
                    items += 1;
                }
                if playing != film {
                    film = playing;
                    if !film.is_empty() {
                        films += 1;
                        println!(
                            "  {} s: film {film}",
                            g(f64::from((clock - 1000) as f32 / 1000.0))
                        );
                    }
                }
                if clock - item_since > 60000 {
                    engine.tutorial_key(28); // DIK_RETURN
                    item_since = clock;
                    keys += 1;
                }
                clock += 100;
            }
            println!(
                "== sequence {sequence}: {items} items in {} s, {films} films played, {keys} keys pressed for items that waited",
                g(f64::from((clock - 1000) as f32 / 1000.0))
            );
        }

        // `--lua` runs as during play: the game's UI is the one dialogs go to.
        if !lua.is_empty() {
            engine.set_game_ui_active(true);
        }
        for code in &lua {
            run_lua(&engine, code);
        }

        if !console_saves.borrow().is_empty() {
            println!("== console saves: {}", console_saves.borrow().join(" | "));
        }
        if !save_to.is_empty() {
            let saved = noolith_data::saved_game::SavedGame {
                version: 2,
                game: "harness".to_string(),
                level: engine.level_name(),
                game_time: engine.host().game_time(),
                time_of_day: f64::from(time_of_day.get()),
                difficulty: engine.game_difficulty(),
                actor_health: f64::from(actor.borrow().condition.health),
                actor: actor.borrow().to_json(),
                engine: engine.save_engine_json(),
                ..noolith_data::saved_game::SavedGame::default()
            };
            let ok = saved.write(std::path::Path::new(&save_to));
            println!(
                "== saved game: {} -> {}",
                save_to,
                if ok { "ok" } else { "failed" }
            );
        }

        {
            // The post-process effectors left playing (the scripts' or `--lua`'s), half a
            // second on.
            let mut now = Default::default();
            for _ in 0..15 {
                now = engine.update_post_effectors(dt as f32 / 1000.0);
            }
            print!(
                "== post-process: {} effectors playing",
                engine.post_effectors_playing()
            );
            if !now.is_identity(1e-4) {
                let f = |v: f32| g(f64::from(v));
                print!(
                    "; base {} {} {}, add {} {} {}, gray {}, blur {}, duality {} {}, noise {}",
                    f(now.color_base[0]),
                    f(now.color_base[1]),
                    f(now.color_base[2]),
                    f(now.color_add[0]),
                    f(now.color_add[1]),
                    f(now.color_add[2]),
                    f(now.gray),
                    f(now.blur),
                    f(now.duality_h),
                    f(now.duality_v),
                    f(now.noise_intensity)
                );
            }
            println!();
        }

        if assume_sounds {
            println!("== sounds assumed present: {}", assumed.get());
        }
        println!(
            "== script errors: {} ({} different), warnings: {}",
            counts.errors.get(),
            counts.seen.borrow().len(),
            counts.warnings.get()
        );
        let missing = engine.missing_api();
        println!(
            "== engine functions asked for that aren't ported: {}",
            missing.len()
        );
        for m in missing {
            println!("  missing {m}");
        }
        0
    }
}

#[cfg(has_luajit)]
fn main() {
    std::process::exit(harness::main());
}

#[cfg(not(has_luajit))]
fn main() {
    eprintln!("built without LuaJIT: set NOOLITH_LUAJIT_LIB_DIR and build again");
    std::process::exit(2);
}
