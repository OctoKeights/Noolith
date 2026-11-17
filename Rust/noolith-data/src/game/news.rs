//! The actor's news. The port of
//! `Converter/NoolithData/include/NoolithData/Game/News.h` (OpenXRay xrGame:
//! `GAME_NEWS_DATA`, and `CActor::AddGameNews` and its deferred messages): what
//! the scripts' `give_game_news` shows on the HUD's message list, and the PDA's
//! log keeps.

/// The ms on the HUD.
pub const DEFAULT_NEWS_SHOW_TIME: i32 = 5000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GameNewsType {
    #[default]
    News = 0,
    Talk = 1,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GameNews {
    pub kind: GameNewsType,
    /// A string table id, or the text itself.
    pub caption: String,
    /// A string table id, or the text itself.
    pub text: String,
    pub texture: String,
    /// Left, top, right and bottom, or all 0 for the texture's own.
    pub texture_rect: [f32; 4],
    pub show_time: i32,
    /// The game time, in ms.
    pub receive_time: u64,
}

impl Default for GameNews {
    fn default() -> Self {
        GameNews {
            kind: GameNewsType::News,
            caption: String::new(),
            text: String::new(),
            texture: String::new(),
            texture_rect: [0.0; 4],
            show_time: DEFAULT_NEWS_SHOW_TIME,
            receive_time: 0,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct NewsLog {
    all: Vec<GameNews>,
    /// News waiting, each with the engine's time it is added at.
    deferred: Vec<(GameNews, u32)>,
    unseen: usize,
}

impl NewsLog {
    /// `CActor::AddGameNews`: stamped with the game time and kept. The HUD takes it
    /// with [`NewsLog::take_new`].
    pub fn add(&mut self, mut news: GameNews, game_time: u64) {
        news.receive_time = game_time;
        self.all.push(news);
        self.unseen += 1;
    }

    /// `AddGameNews_deffered`: added once `delay_ms` of the engine's clock have
    /// passed.
    pub fn add_deferred(&mut self, news: GameNews, delay_ms: u32, time_global_ms: u32) {
        self.deferred
            .push((news, time_global_ms.wrapping_add(delay_ms)));
    }

    /// `UpdateDefferedMessages`.
    pub fn update(&mut self, time_global_ms: u32, game_time: u64) {
        let mut i = 0;
        while i < self.deferred.len() {
            if self.deferred[i].1 > time_global_ms {
                i += 1;
                continue;
            }
            let (news, _) = self.deferred.remove(i);
            self.add(news, game_time);
        }
    }

    /// `ClearGameNews`.
    pub fn clear(&mut self) {
        self.all.clear();
        self.deferred.clear();
        self.unseen = 0;
    }

    /// Returns everything received, oldest first (the PDA's log).
    pub fn all(&self) -> &[GameNews] {
        &self.all
    }

    pub fn deferred_count(&self) -> usize {
        self.deferred.len()
    }

    /// Returns the news received since the last call. The HUD's message list shows
    /// each for its `show_time`.
    pub fn take_new(&mut self) -> Vec<GameNews> {
        let fresh = self.all[self.all.len() - self.unseen..].to_vec();
        self.unseen = 0;
        fresh
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The C++ tests' `TestNews`.
    #[test]
    fn news() {
        let mut log = NewsLog::default();
        log.add(
            GameNews {
                text: "now".to_string(),
                ..GameNews::default()
            },
            5000,
        );
        log.add_deferred(
            GameNews {
                text: "later".to_string(),
                show_time: 3000,
                ..GameNews::default()
            },
            2000,
            10000,
        );
        // Delayed news waits for its time.
        log.update(11999, 6000);
        assert!(
            log.all().len() == 1 && log.all()[0].receive_time == 5000 && log.deferred_count() == 1
        );
        // The HUD takes each news once.
        assert!(log.take_new().len() == 1 && log.take_new().is_empty());
        // Delayed news arrives stamped with the game time it arrived at.
        log.update(12000, 7000);
        let fresh = log.take_new();
        assert!(
            log.all().len() == 2
                && fresh.len() == 1
                && fresh[0].text == "later"
                && fresh[0].receive_time == 7000
                && fresh[0].show_time == 3000
        );
        // Clearing forgets everything.
        log.clear();
        assert!(log.all().is_empty() && log.deferred_count() == 0 && log.take_new().is_empty());
    }
}
