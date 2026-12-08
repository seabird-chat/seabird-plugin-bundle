use std::sync::Mutex;
use std::time::{Duration, Instant};

use rand::seq::SliceRandom;

use crate::prelude::*;

// A streak resets after this long without a cowbell.
const RESET_AFTER: Duration = Duration::from_secs(10 * 60);

// The streak value that delivers the climax and punchline, then starts over.
const STREAK_MAX: u32 = 5;

// Pause between the climax and the punchline.
const PUNCHLINE_DELAY: Duration = Duration::from_secs(3);

// Streak 1: a polite opening tonk.
const MILD: &[&str] = &[
    "*clonk*",
    "Just a little cowbell. As a treat.",
    "Is that... a cowbell I hear?",
    "This channel now has 3% more cowbell.",
    "Have you tried turning it off and adding more cowbell?",
    "Seabird has evaluated your request and determined it lacks cowbell.",
];

// Streaks 2-3: the fever sets in.
const BUILDING: &[&str] = &[
    "Guess what? I've got a fever.",
    "I got a fever, and the only prescription is more cowbell.",
    "Really explore the studio space.",
    "I've done the math. It's more cowbell.",
    "I put my pants on one leg at a time. Then I play cowbell.",
    "Don't fear the cowbell.",
    "This song needs more cowbell. They all do.",
];

// Streak 4: no going back.
const UNHINGED: &[&str] = &[
    "Warning: cowbell approaching dangerous levels. Proceeding anyway.",
    "The Bruce Dickinson demands more cowbell.",
    "The cow would like its bell back. Too bad.",
    "Achievement unlocked: explored the studio space.",
    "Every cow within fifty miles just looked up.",
    "The neighbors are complaining. Louder.",
];

const CLIMAX: &str = "Okay, okay. I can pull it back a bit.";
const PUNCHLINE: &str = "...nah. I gotta have more cowbell, baby!";

struct Streak {
    count: u32,
    last: Instant,
}

pub struct CowbellPlugin {
    streaks: Mutex<HashMap<String, Streak>>,
}

impl CowbellPlugin {
    // Advance the streak for a channel and return its new value.
    fn bump(&self, key: &str, now: Instant) -> u32 {
        let mut streaks = self.streaks.lock().unwrap();
        let streak = streaks.entry(key.to_string()).or_insert(Streak {
            count: 0,
            last: now,
        });

        if now.duration_since(streak.last) > RESET_AFTER || streak.count >= STREAK_MAX {
            streak.count = 0;
        }

        streak.count += 1;
        streak.last = now;
        streak.count
    }

    async fn handle_cowbell(&self, ctx: &Arc<Context>) -> Result<()> {
        let key = match ctx.target_channel_id() {
            Some(channel) => format!("channel:{channel}"),
            None => format!("user:{}", ctx.sender().unwrap_or_default()),
        };

        let streak = self.bump(&key, Instant::now());
        ctx.reply(&message_for(streak)?).await?;

        // Spawn the punchline so the pause doesn't stall the event loop.
        if streak >= STREAK_MAX {
            let ctx = ctx.clone();
            tokio::spawn(async move {
                tokio::time::sleep(PUNCHLINE_DELAY).await;
                let res = ctx.reply(PUNCHLINE).await;
                crate::check_err(&ctx, res).await;
            });
        }

        Ok(())
    }
}

fn message_for(streak: u32) -> Result<String> {
    let (bells, line) = match streak {
        1 => (1, choose(MILD)?),
        2 => (2, choose(BUILDING)?),
        3 => (3, choose(BUILDING)?),
        4 => (4, choose(UNHINGED)?),
        _ => (5, CLIMAX),
    };

    Ok(format!("{} {line}", "🔔".repeat(bells)))
}

fn choose(lines: &'static [&'static str]) -> Result<&'static str> {
    lines
        .choose(&mut rand::thread_rng())
        .copied()
        .ok_or_else(|| format_err!("no cowbell lines available"))
}

#[async_trait]
impl Plugin for CowbellPlugin {
    fn new_from_env() -> Result<Self> {
        Ok(CowbellPlugin {
            streaks: Mutex::new(HashMap::new()),
        })
    }

    fn command_metadata(&self) -> Vec<CommandMetadata> {
        vec![CommandMetadata {
            name: "cowbell".to_string(),
            short_help: "usage: cowbell. Adds more cowbell.".to_string(),
            full_help: "adds more cowbell. Keep going, the channel needs it.".to_string(),
        }]
    }

    async fn run(self, bot: Arc<Client>) -> Result<()> {
        let mut stream = bot.subscribe();

        while let Ok(ctx) = stream.recv().await {
            let res = match ctx.as_event() {
                Ok(Event::Command("cowbell", _)) => self.handle_cowbell(&ctx).await,
                _ => Ok(()),
            };

            crate::check_err(&ctx, res).await;
        }

        Err(format_err!("cowbell plugin lagged"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugin() -> CowbellPlugin {
        CowbellPlugin::new_from_env().unwrap()
    }

    #[test]
    fn streak_wraps_after_climax() {
        let p = plugin();
        let now = Instant::now();
        let counts: Vec<u32> = (0..11).map(|_| p.bump("a", now)).collect();
        assert_eq!(counts, vec![1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1]);
    }

    #[test]
    fn streak_resets_when_idle() {
        let p = plugin();
        let now = Instant::now();
        p.bump("a", now);
        p.bump("a", now);
        let later = now + RESET_AFTER + Duration::from_secs(1);
        assert_eq!(p.bump("a", later), 1);
    }

    #[test]
    fn streaks_are_per_key() {
        let p = plugin();
        let now = Instant::now();
        p.bump("a", now);
        p.bump("a", now);
        assert_eq!(p.bump("b", now), 1);
    }

    #[test]
    fn messages_escalate() {
        assert!(message_for(1).unwrap().starts_with("🔔 "));
        assert!(message_for(2).unwrap().starts_with("🔔🔔 "));
        assert!(message_for(3).unwrap().starts_with("🔔🔔🔔 "));
        assert!(message_for(4).unwrap().starts_with("🔔🔔🔔🔔 "));
        assert_eq!(
            message_for(5).unwrap(),
            format!("{} {CLIMAX}", "🔔".repeat(5))
        );
    }
}
