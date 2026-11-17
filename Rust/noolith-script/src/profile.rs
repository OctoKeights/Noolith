//! The scripts' profiler, the port of `ScriptProfile.cpp`: LuaJIT's sampling
//! profiler (`luaJIT_profile_start`, as `luajit -jp` uses it). Each sample's
//! call stack is counted as it comes (in the VM, between instructions), then
//! summed per function and per line when the profile stops.

use crate::engine::Core;
use crate::ffi::*;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{c_int, c_void};

/// What the profiler has gathered, for an engine.
#[derive(Default)]
pub struct Profile {
    profiling: Cell<bool>,
    dropping: Cell<bool>,
    /// Root first, with ';' between: samples.
    stacks: RefCell<BTreeMap<String, i32>>,
    /// The leaf's module:line: samples.
    lines: RefCell<BTreeMap<String, i32>>,
    /// LuaJIT's VM state of each sample.
    states: RefCell<BTreeMap<u8, i32>>,
}

/// A profile (`Engine::ProfileReport`).
#[derive(Clone, Debug, Default)]
pub struct ProfileReport {
    pub samples: i32,
    /// The VM's states, then the functions with the most samples (their own, and
    /// with what they call), then the lines with the most.
    pub summary: String,
    /// One line per call stack, root first, with its samples ("a;b;c 12"), which
    /// flame graph tools (speedscope, flamegraph.pl) read.
    pub folded: String,
}

fn percent(part: i32, whole: i32) -> String {
    format!(
        "{:5.1}%",
        if whole > 0 {
            100.0 * f64::from(part) / f64::from(whole)
        } else {
            0.0
        }
    )
}

/// Returns the entries with the most samples, as lines " 12.3% 456 name".
fn top(counts: &BTreeMap<String, i32>, total: i32, top: usize) -> String {
    let mut sorted: Vec<(&String, &i32)> = counts.iter().collect();
    sorted.sort_by(|a, b| b.1.cmp(a.1));
    sorted
        .iter()
        .take(top)
        .map(|(name, count)| format!("  {} {:6}  {name}\n", percent(**count, total), count))
        .collect()
}

/// Returns a dumped stack's text.
unsafe fn dump(l: *mut lua_State, format: &std::ffi::CStr, depth: c_int) -> String {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        let mut length = 0usize;
        let text = luaJIT_profile_dumpstack(l, format.as_ptr(), depth, &mut length);
        if text.is_null() {
            return String::new();
        }
        let bytes = std::slice::from_raw_parts(text.cast::<u8>(), length);
        noolith_data::text::from_game_bytes(bytes)
    }
}

unsafe extern "C" fn sample(data: *mut c_void, l: *mut lua_State, samples: c_int, vmstate: c_int) {
    // SAFETY: the callers pass a live Lua state, as every function on the Lua side
    // has.
    unsafe {
        let core = &*(data as *const Core);
        let profile = &core.profile;
        if profile.dropping.get() {
            return;
        }
        // The Lua functions, root first ('F': module:name, or module:line when it has
        // no name).
        let mut stack = dump(l, c"F;", -64);
        while stack.ends_with(';') {
            stack.pop();
        }
        // Time spent beyond the Lua function itself: in C (the engine's functions,
        // luabind), the garbage collector or the JIT compiler.
        let beyond = match vmstate as u8 {
            b'C' => Some("[C]"),
            b'G' => Some("[GC]"),
            b'J' => Some("[JIT compiler]"),
            _ => None,
        };
        if let Some(beyond) = beyond {
            if !stack.is_empty() {
                stack.push(';');
            }
            stack += beyond;
        }
        if stack.is_empty() {
            stack = "[no Lua]".to_string();
        }
        *profile.stacks.borrow_mut().entry(stack).or_insert(0) += samples;
        let mut line = dump(l, c"l", 1);
        if line.is_empty() {
            line = "[no Lua]".to_string();
        }
        *profile.lines.borrow_mut().entry(line).or_insert(0) += samples;
        *profile
            .states
            .borrow_mut()
            .entry(vmstate as u8)
            .or_insert(0) += samples;
    }
}

impl Core {
    /// Starts the scripts' sampling profiler, which takes the call stack every
    /// `interval_ms` (JIT-compiled code included): where the scripts' time goes
    /// between `start_profile` and `stop_profile`. One profile at a time.
    pub fn start_profile(&self, interval_ms: i32) {
        let profile = &self.profile;
        if profile.profiling.get() {
            return;
        }
        profile.stacks.borrow_mut().clear();
        profile.lines.borrow_mut().clear();
        profile.states.borrow_mut().clear();
        // Line-level, every `interval_ms`.
        let mode = std::ffi::CString::new(format!("li{}", interval_ms.max(1))).unwrap_or_default();
        // SAFETY: the engine's own state; `sample` is given this core as its data, and
        // the profiler is stopped before the core goes.
        unsafe {
            luaJIT_profile_start(
                self.state(),
                mode.as_ptr(),
                sample,
                (self as *const Core).cast_mut().cast(),
            )
        };
        profile.profiling.set(true);
    }

    pub fn is_profiling(&self) -> bool {
        self.profile.profiling.get()
    }

    /// LuaJIT's profiler counts timer ticks while no script runs too, and charges
    /// them to the next line that runs. Called before the scripts' frame (between
    /// frames nothing of theirs runs), this drops the ticks gathered since.
    pub fn drop_profile_gap(&self) {
        if !self.profile.profiling.get() {
            return;
        }
        // Any Lua instruction delivers the pending samples to the sampler, which drops
        // them now.
        self.profile.dropping.set(true);
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        unsafe {
            let l = self.state();
            let code = c"return";
            if luaL_loadbuffer(l, code.as_ptr(), 6, code.as_ptr()) == 0 {
                lua_pcall(l, 0, 0, 0);
            } else {
                lua_settop(l, -2);
            }
        }
        self.profile.dropping.set(false);
    }

    pub fn stop_profile(&self, top_count: usize) -> ProfileReport {
        let mut report = ProfileReport::default();
        let profile = &self.profile;
        if !profile.profiling.get() {
            return report;
        }
        // SAFETY: the engine's own Lua state, which lives as long as the engine does.
        unsafe { luaJIT_profile_stop(self.state()) };
        profile.profiling.set(false);

        let (mut own, mut total) = (BTreeMap::new(), BTreeMap::new());
        for (stack, count) in profile.stacks.borrow().iter() {
            report.samples += count;
            report.folded += &format!("{stack} {count}\n");
            let frames: Vec<&str> = stack.split(';').collect();
            if let Some(last) = frames.last() {
                *own.entry(last.to_string()).or_insert(0) += count;
            }
            // Each function once per stack, however often it recurses.
            for frame in frames.iter().collect::<BTreeSet<_>>() {
                *total.entry(frame.to_string()).or_insert(0) += count;
            }
        }
        let n = report.samples;
        let names = [
            (b'N', "compiled Lua"),
            (b'I', "interpreted Lua"),
            (b'C', "C (engine functions, luabind)"),
            (b'G', "garbage collector"),
            (b'J', "JIT compiler"),
        ];
        let mut states = String::new();
        for (state, name) in names {
            if let Some(count) = profile.states.borrow().get(&state) {
                if !states.is_empty() {
                    states += ", ";
                }
                states += &format!("{name} {}", percent(*count, n));
            }
        }
        report.summary = format!(
            "{n} samples: {states}\nFunctions by their own samples (C and the garbage collector apart):\n{}Functions by samples with what they call:\n{}Lines (the Lua line running, or calling into C):\n{}",
            top(&own, n, top_count),
            top(&total, n, top_count),
            top(&profile.lines.borrow(), n, top_count)
        );
        profile.stacks.borrow_mut().clear();
        profile.lines.borrow_mut().clear();
        profile.states.borrow_mut().clear();
        report
    }
}

#[cfg(test)]
mod tests {
    use crate::engine::tests::engine;

    #[test]
    fn a_profile_counts_the_scripts_samples() {
        let (engine, _) = engine(&[
            ("configs/system.ltx", ""),
            (
                "scripts/busy.script",
                "function spin(n) local x = 0 for i = 1, n do x = x + math.sin(i) end return x end",
            ),
        ]);
        assert!(engine.stop_profile(10).samples == 0 && !engine.is_profiling());
        engine.start_profile(1);
        assert!(engine.is_profiling());
        engine.drop_profile_gap();
        let started = std::time::Instant::now();
        while started.elapsed().as_millis() < 60 {
            let _ = engine.run_string("busy.spin(200000)");
        }
        let report = engine.stop_profile(5);
        assert!(!engine.is_profiling());
        assert!(report.samples > 0, "{report:?}");
        assert!(
            report
                .summary
                .starts_with(&format!("{} samples: ", report.samples)),
            "{}",
            report.summary
        );
        assert!(
            report.summary.contains("Functions by their own samples")
                && report.summary.contains("Lines (the Lua line running"),
            "{}",
            report.summary
        );
        assert!(
            report.folded.lines().all(|line| line
                .rsplit_once(' ')
                .is_some_and(|(_, count)| count.parse::<i32>().is_ok())),
            "{}",
            report.folded
        );
        assert!(report.folded.contains("busy.script:"), "{}", report.folded);
        // A second profile starts afresh.
        engine.start_profile(1);
        let again = engine.stop_profile(5);
        assert!(again.samples <= report.samples);
    }
}
