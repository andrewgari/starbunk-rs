//! End-to-end table flow against a recording outbox: the spectator thread,
//! the spoiler rules and the turn loop.

use headcase::bot::ids::Route;
use headcase::bot::{Engine, EngineConfig, OutMsg, Outbox};
use headcase::catalog::builtin_library;
use headcase::game::Answer;
use headcase::store::{Librarian, MemoryStore};
use rand::rngs::StdRng;
use rand::SeedableRng;
use std::sync::{Arc, Mutex};

const CHANNEL: u64 = 100;
const THREAD: u64 = 900;
const ANN: u64 = 1;
const BO: u64 = 2;
const SAM: u64 = 3; // spectator

#[derive(Debug, Clone, PartialEq, Eq)]
enum Op {
    Send { channel: u64, msg: OutMsg },
    Edit { channel: u64, msg: OutMsg },
    OpenThread { channel: u64 },
    AddToThread { thread: u64, user: u64 },
    Close { thread: u64, delete: bool },
    Dm { user: u64 },
}

#[derive(Debug, Default)]
struct Recorder(Mutex<Vec<Op>>);

impl Recorder {
    fn ops(&self) -> Vec<Op> {
        self.0.lock().unwrap().clone()
    }
    fn sent_to(&self, ch: u64) -> Vec<OutMsg> {
        self.ops()
            .into_iter()
            .filter_map(|o| match o {
                Op::Send { channel, msg } | Op::Edit { channel, msg } if channel == ch => Some(msg),
                _ => None,
            })
            .collect()
    }
}

#[async_trait::async_trait]
impl Outbox for Recorder {
    async fn send(&self, channel: u64, msg: OutMsg) -> anyhow::Result<u64> {
        let mut ops = self.0.lock().unwrap();
        ops.push(Op::Send { channel, msg });
        Ok(5000 + ops.len() as u64)
    }
    async fn edit(&self, channel: u64, _message: u64, msg: OutMsg) -> anyhow::Result<()> {
        self.0.lock().unwrap().push(Op::Edit { channel, msg });
        Ok(())
    }
    async fn open_private_thread(&self, channel: u64, _name: &str) -> anyhow::Result<u64> {
        self.0.lock().unwrap().push(Op::OpenThread { channel });
        Ok(THREAD)
    }
    async fn add_to_thread(&self, thread: u64, user: u64) -> anyhow::Result<()> {
        self.0
            .lock()
            .unwrap()
            .push(Op::AddToThread { thread, user });
        Ok(())
    }
    async fn close_thread(&self, thread: u64, delete: bool) -> anyhow::Result<()> {
        self.0.lock().unwrap().push(Op::Close { thread, delete });
        Ok(())
    }
    async fn dm(&self, user: u64, _text: &str) -> anyhow::Result<()> {
        self.0.lock().unwrap().push(Op::Dm { user });
        Ok(())
    }
}

async fn engine(seed: u64) -> (Engine, Arc<Recorder>) {
    let rec = Arc::new(Recorder::default());
    let lib = Librarian::load(Arc::new(MemoryStore::new(builtin_library())))
        .await
        .unwrap();
    let e = Engine::new(
        Arc::new(lib),
        rec.clone(),
        None,
        StdRng::seed_from_u64(seed),
        EngineConfig::default(),
    );
    (e, rec)
}

/// The character each player was dealt, read off the spectator board.
fn dealt(rec: &Recorder, player: &str) -> String {
    let board = &rec.sent_to(THREAD)[0].text;
    let start = format!("**{player}** is **");
    let rest = &board[board.find(&start).expect("player on board") + start.len()..];
    rest[..rest.find("**").unwrap()].replace('\\', "")
}

/// The player whose turn the spectator thread last announced.
fn on_turn(rec: &Recorder) -> u64 {
    let last = rec
        .sent_to(THREAD)
        .into_iter()
        .rev()
        .find(|m| m.text.contains("Turn "))
        .unwrap();
    if last.text.contains("**Ann**") {
        ANN
    } else {
        BO
    }
}

fn last_question_seq(rec: &Recorder) -> u64 {
    let msg = rec
        .sent_to(CHANNEL)
        .into_iter()
        .rev()
        .find(|m| !m.buttons.is_empty())
        .unwrap();
    match Route::parse(&msg.buttons[0].id) {
        Some(Route::Answer { seq, .. }) => seq,
        other => panic!("not an answer button: {other:?}"),
    }
}

async fn dealt_table(seed: u64) -> (Engine, Arc<Recorder>) {
    let (e, rec) = engine(seed).await;
    e.new_lobby(CHANNEL, ANN, "Ann", None).await;
    e.join(CHANNEL, BO, "Bo").await;
    e.spectate(CHANNEL, SAM).await;
    e.start(CHANNEL, ANN).await;
    (e, rec)
}

#[tokio::test]
async fn spectators_see_both_characters_and_players_never_join_the_thread() {
    let (_e, rec) = dealt_table(7).await;
    let ops = rec.ops();
    assert!(ops.contains(&Op::OpenThread { channel: CHANNEL }));
    assert!(ops.contains(&Op::AddToThread {
        thread: THREAD,
        user: SAM
    }));
    let board = &rec.sent_to(THREAD)[0].text;
    assert!(board.contains(&dealt(&rec, "Ann")) && board.contains(&dealt(&rec, "Bo")));
    for op in &ops {
        if let Op::AddToThread { user, .. } = op {
            assert!(
                *user != ANN && *user != BO,
                "a player was added to the spectator thread"
            );
        }
    }
}

#[tokio::test]
async fn a_player_cant_spectate_or_peek_at_their_own_character() {
    let (e, rec) = dealt_table(11).await;
    let reply = e.spectate(CHANNEL, ANN).await;
    assert!(!reply.contains("<#"), "{reply}");
    assert!(!rec.ops().contains(&Op::AddToThread {
        thread: THREAD,
        user: ANN
    }));
    let peek = e.peek(CHANNEL, ANN);
    assert!(peek.contains(&dealt(&rec, "Bo")));
    assert!(!peek.contains(&dealt(&rec, "Ann")));
    let all = e.peek(CHANNEL, SAM);
    assert!(all.contains(&dealt(&rec, "Ann")) && all.contains(&dealt(&rec, "Bo")));
}

#[tokio::test]
async fn a_full_game_keeps_spoilers_out_of_the_channel_until_the_end() {
    for seed in 0..25 {
        full_game(seed).await;
    }
}

async fn full_game(seed: u64) {
    let (e, rec) = dealt_table(seed).await;
    let (ann_is, bo_is) = (dealt(&rec, "Ann"), dealt(&rec, "Bo"));

    // A wrong guess, then each player solves on their next turn.
    let mut solved = Vec::new();
    for _ in 0..6 {
        if solved.len() == 2 {
            break;
        }
        let me = on_turn(&rec);
        let other = if me == ANN { BO } else { ANN };
        e.ask(CHANNEL, me, "Do I wear a cape?").await;
        e.answer(CHANNEL, last_question_seq(&rec), other, Answer::No)
            .await;
        let mine = if me == ANN { &ann_is } else { &bo_is };
        if solved.is_empty()
            && me == ANN
            && !rec.sent_to(THREAD).iter().any(|m| m.text.contains("wrong"))
        {
            e.guess(CHANNEL, me, "Nobody In Particular").await;
        } else {
            e.guess(CHANNEL, me, mine).await;
            solved.push(me);
        }
    }
    assert_eq!(solved.len(), 2, "both players should have solved");

    // A character is named in the channel only once its own player has
    // guessed it. (Other players could already see it with peek.)
    let channel = rec.sent_to(CHANNEL);
    for (player, is) in [("Ann", &ann_is), ("Bo", &bo_is)] {
        let solved_at = channel
            .iter()
            .position(|m| {
                m.text.contains(&format!("**{player}** guessed")) && m.text.contains(is.as_str())
            })
            .expect("solve message");
        for m in &channel[..solved_at] {
            assert!(
                !m.text.contains(is.as_str()),
                "{player}'s character spoiled: {}",
                m.text
            );
        }
    }
    for m in rec.sent_to(THREAD) {
        assert!(
            !m.text.contains("<@"),
            "mention in spectator thread: {}",
            m.text
        );
        assert!(m.ping.is_empty());
    }
    let thread_text: String = rec.sent_to(THREAD).iter().map(|m| m.text.clone()).collect();
    assert!(thread_text.contains("Do I wear a cape?") && thread_text.contains("wrong"));
    assert!(rec.ops().contains(&Op::Close {
        thread: THREAD,
        delete: false
    }));
    assert!(e.peek(CHANNEL, SAM).contains("no game") || !e.peek(CHANNEL, SAM).contains(&ann_is));
}

#[tokio::test]
async fn only_the_other_players_can_answer() {
    let (e, rec) = dealt_table(5).await;
    let me = on_turn(&rec);
    e.ask(CHANNEL, me, "Am I tall?").await;
    let seq = last_question_seq(&rec);
    let reply = e.answer(CHANNEL, seq, me, Answer::Yes).await;
    assert!(
        !rec.sent_to(THREAD)
            .iter()
            .any(|m| m.text.contains("answered")),
        "{reply}"
    );
}

#[tokio::test]
async fn solo_deals_in_dms_and_needs_an_llm_for_questions() {
    let (e, rec) = engine(1).await;
    assert_eq!(e.solo_start(ANN, None).await, "Check your DMs!");
    assert_eq!(rec.ops(), vec![Op::Dm { user: ANN }]);
    let reply = e.solo_message(ANN, "Am I a wizard?").await;
    assert!(!reply.to_lowercase().contains("yes"), "{reply}");
    assert!(e.solo_message(BO, "hi").await.contains("/headcase solo"));
}
