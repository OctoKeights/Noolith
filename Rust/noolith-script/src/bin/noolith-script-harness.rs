//! The script harness in Rust (the port of `Converter/ScriptHarness/main.cpp`, as far as the
//! engine goes yet): runs a converted game's scripts the way the game drives the script engine:
//! the engine's start, a new game, the actor's object, then frames of the actor and the A-Life
//! simulation. It reports what the C++ harness reports, in its words, so the two can be compared
//! line by line.
//!
//!   noolith-script-harness <converted game folder> <level> [seconds] [options]
//!     --talk                 try a talk with every living person on the level
//!     --assume-sounds        take a sound set the data hasn't got as present (its first file)
//!     --quiet                only errors and the summary
//!     --seed <number>        seed the scripts' math.random with it once the engine has started
//!     --new-game-lua <code>  run Lua as soon as the new game is made, and print what it returns
//!     --lua <code>           run Lua at the end and print what it returns
//!
//! Still the C++ harness's alone: --at, --tips, --search, --trade,
//! --sequence, --upgrades, --stub-marshal.

#[cfg(has_luajit)]
mod harness {
    use noolith_script::engine::{DiskHost, FrameInfo};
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
        /// each different error and warning, with how often it came
        seen: RefCell<BTreeMap<String, u32>>,
    }

    /// The harness's host: the disk host's files and clock, the log printed (each different
    /// error and warning once).
    struct HarnessHost {
        disk: DiskHost,
        quiet: bool,
        counts: Rc<Counts>,
    }

    /// The first 160 bytes of a text, cut at a character.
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
        fn time_global(&self) -> u32 {
            self.disk.time_global()
        }
        fn game_time(&self) -> u64 {
            self.disk.game_time()
        }
        fn frame(&self) -> FrameInfo {
            FrameInfo::default()
        }
    }

    /// A number as C++'s stream writes a float: six significant digits, no trailing zeros.
    fn g(value: f64) -> String {
        if value == 0.0 {
            return "0".to_string();
        }
        let exponent = value.abs().log10().floor() as i32;
        let scientific = format!("{value:.5e}");
        // (The rounding may have carried into the next power of ten.)
        let exponent = scientific.split('e').nth(1).and_then(|e| e.parse::<i32>().ok()).unwrap_or(exponent);
        if !(-5..6).contains(&exponent) {
            let (mantissa, _) = scientific.split_once('e').unwrap_or((&scientific, ""));
            let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
            return format!("{mantissa}e{}{:02}", if exponent < 0 { '-' } else { '+' }, exponent.abs());
        }
        let fixed = format!("{value:.*}", (5 - exponent).max(0) as usize);
        if fixed.contains('.') {
            fixed.trim_end_matches('0').trim_end_matches('.').to_string()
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
            eprintln!("noolith-script-harness <converted game folder> <level> [seconds] [--talk] [--assume-sounds] [--quiet] [--seed number] [--new-game-lua code]... [--lua code]...");
            return 2;
        }
        let (data_dir, level) = (args[1].clone(), args[2].clone());
        // (The seconds are the third argument, unless it is an option.)
        let seconds = args.get(3).filter(|a| !a.starts_with('-')).map_or(10.0, |a| noolith_data::text::atof(a));
        let (mut lua, mut new_game_lua, mut seed) = (Vec::new(), Vec::new(), None);
        let disk = DiskHost::default();
        let (mut quiet, mut talk) = (false, false);
        let mut i = 3;
        while i < args.len() {
            let a = args[i].as_str();
            match a {
                "--assume-sounds" => disk.assume_sounds.set(true),
                "--quiet" => quiet = true,
                "--talk" => talk = true,
                "--lua" if i + 1 < args.len() => {
                    i += 1;
                    lua.push(args[i].clone());
                }
                "--new-game-lua" if i + 1 < args.len() => {
                    i += 1;
                    new_game_lua.push(args[i].clone());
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

        let (clock, time_of_day, assumed) = (disk.time_ms.clone(), disk.time_of_day.clone(), disk.assumed.clone());
        let assume_sounds = disk.assume_sounds.get();
        let counts = Rc::new(Counts::default());
        let host = HarnessHost { disk, quiet, counts: counts.clone() };
        let mut engine = Engine::new(Box::new(host), &data_dir);
        // The player as the persistent game makes them (MakeNewActor).
        let catalogue = Rc::new(noolith_data::game::items::ItemCatalogue::new(Some(Rc::new(engine.system_ini().borrow().clone()))));
        let actor = Rc::new(RefCell::new(noolith_data::game::actor::Actor::default()));
        {
            let read = |path: &str| engine.host().read_file(&format!("{}/{}", engine.config_dir(), path.replace('\\', "/"))).map(|bytes| noolith_data::text::from_game_bytes(&bytes));
            actor.borrow_mut().new_game(&catalogue, Some(&read));
        }
        let started = engine.start();
        println!("== start: {} ({} s)", if started { "ok" } else { "with errors" }, elapsed());
        engine.set_game_actor(Some(actor.clone()));
        engine.set_level_name(&level);
        if let Some(seed) = &seed {
            if let Err(error) = engine.run_string(&format!("math.randomseed({})", noolith_data::text::strtoul(seed))) {
                println!("--seed: {error}");
            }
        }
        let game = engine.start_game();
        println!("== new game: {} ({} s)", game.as_ref().map_or_else(|error| format!("failed: {error}"), |()| "ok".to_string()), elapsed());
        for code in &new_game_lua {
            run_lua(&engine, code);
        }

        // The actor where the game puts it.
        let mut spawn = ObjectSpawn { id: 0, name: "actor".to_string(), section: "actor".to_string(), ..ObjectSpawn::default() };
        match engine.run_string("local a = alife():actor() local p = a.position return p.x, p.y, p.z") {
            Ok(position) if position.len() == 3 => {
                for (k, text) in position.iter().enumerate() {
                    spawn.position[k] = noolith_data::text::atof(text) as f32;
                }
            }
            Ok(_) => println!("actor position: "),
            Err(error) => println!("actor position: {error}"),
        }
        spawn.direction = [0.0, 0.0, 1.0];
        println!("== actor at {} {} {}", g(f64::from(spawn.position[0])), g(f64::from(spawn.position[1])), g(f64::from(spawn.position[2])));
        let (position, direction) = (spawn.position, spawn.direction);
        let actor_object = engine.spawn_object(spawn);
        println!("== actor object: {}", if actor_object.is_some() { "made" } else { "refused" });

        let dt = 33u32;
        let frames = (seconds * 1000.0 / f64::from(dt)) as i32;
        let (mut online, mut offline) = (0, 0);
        for _ in 0..frames {
            clock.set(clock.get() + dt);
            time_of_day.set(time_of_day.get() + dt as f32 / 1000.0 * 10.0);
            if let Some(actor) = &actor_object {
                engine.update_object(actor, dt, position, direction);
            }
            engine.update_alife(dt);
            engine.update_post_effectors(dt as f32 / 1000.0);
            for s in engine.alife_switches.borrow_mut().drain(..) {
                if s.online {
                    online += 1;
                } else {
                    offline += 1;
                }
            }
        }
        println!("== {frames} frames ({} s of game), {online} came online, {offline} went offline ({} s)", g(seconds), elapsed());
        println!("== {}", engine.describe_alife());

        print!("== tasks:");
        for task in engine.tasks().tasks() {
            let t = task.borrow();
            print!(" {}({})", t.id, t.root.state.0 as i32);
        }
        let news = engine.news().borrow().all().to_vec();
        print!("\n== news: {}", news.len());
        for n in &news {
            print!(" [{}: {}]", n.caption, n.text.chars().take(40).collect::<String>());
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
                            let name = engine.run_string(&format!("return level.object_by_id({id}):name()")).ok().and_then(|names| names.into_iter().next());
                            println!("  talk {}: {} questions", name.unwrap_or_else(|| id.to_string()), engine.talk_questions().len());
                            engine.stop_talk();
                        }
                    }
                }
            }
            println!("== talk: {talks} of {people} people on the level");
        }

        for code in &lua {
            run_lua(&engine, code);
        }

        {
            // The post-process effectors left playing (the scripts', or --lua's), half a second on.
            let mut now = Default::default();
            for _ in 0..15 {
                now = engine.update_post_effectors(dt as f32 / 1000.0);
            }
            print!("== post-process: {} effectors playing", engine.post_effectors_playing());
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
        println!("== script errors: {} ({} different), warnings: {}", counts.errors.get(), counts.seen.borrow().len(), counts.warnings.get());
        let missing = engine.missing_api();
        println!("== engine functions asked for that aren't ported: {}", missing.len());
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
