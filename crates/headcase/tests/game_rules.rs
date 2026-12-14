//! The turn loop: ask, answer, guess, pass, hint, give up, assist mode.

use headcase::catalog::{builtin_library, Character};
use headcase::game::{deal, Answer, Game, GameError, GameEvent, Hand, Lobby, Tables, Viewer};
use rand::rngs::StdRng;
use rand::SeedableRng;
use std::time::Duration;

const A: u64 = 1;
const B: u64 = 2;
const C: u64 = 3;
const CH: u64 = 100;

fn hand(name: &str, clues: &[&str]) -> Hand {
    Hand {
        deck_id: "d".into(),
        deck_name: "Deck".into(),
        character: Character {
            id: name.to_lowercase(),
            name: name.into(),
            aliases: vec![],
            clues: clues.iter().map(|s| s.to_string()).collect(),
            obscure: false,
        },
        opening_clue: clues[0].to_string(),
    }
}

fn game(n: usize) -> Game {
    let names = ["Thor", "Loki", "Hulk"];
    let players = (1..=n as u64).map(|u| (u, format!("P{u}"))).collect();
    let hands = names[..n]
        .iter()
        .map(|c| hand(c, &["Is strong", "Is from space", "Has a hammer"]))
        .collect();
    Game::new(A, players, hands)
}

fn ask_and_answer(g: &mut Game, asker: u64, answerer: u64) {
    let ev = g.ask(asker, "Am I a villain?").unwrap();
    let GameEvent::Asked { seq, .. } = ev[0] else {
        panic!("expected Asked")
    };
    g.answer(answerer, seq, Answer::No).unwrap();
}

#[test]
fn a_turn_is_one_question_then_one_guess() {
    let mut g = game(2);
    assert_eq!(g.guess(A, "Thor", true), Err(GameError::AskFirst));
    assert_eq!(g.ask(B, "?"), Err(GameError::NotYourTurn));
    let ev = g.ask(A, "Am I tall?").unwrap();
    let GameEvent::Asked { seq, .. } = ev[0] else {
        panic!()
    };
    assert_eq!(g.ask(A, "again?"), Err(GameError::AlreadyAsked));
    assert_eq!(g.guess(A, "Thor", false), Err(GameError::WaitForAnswer));
    assert_eq!(
        g.answer(A, seq, Answer::Yes),
        Err(GameError::CantAnswerOwnQuestion)
    );
    assert_eq!(
        g.answer(B, seq + 1, Answer::Yes),
        Err(GameError::StaleButton)
    );
    g.answer(B, seq, Answer::Yes).unwrap();
    assert_eq!(
        g.answer(B, seq, Answer::Yes),
        Err(GameError::NoQuestionToAnswer)
    );
    let ev = g.guess(A, "Hulk", false).unwrap();
    assert_eq!(
        ev[0],
        GameEvent::Guessed {
            player: A,
            guess: "Hulk".into(),
            correct: false
        }
    );
    assert_eq!(
        ev[1],
        GameEvent::TurnStarted {
            player: B,
            turn: 1,
            assist: false
        }
    );
    assert_eq!(g.player(A).unwrap().turns, 1);
}

#[test]
fn solving_switches_the_rest_to_assist_mode_and_hints_unlock() {
    let mut g = game(3);
    ask_and_answer(&mut g, A, B);
    let ev = g.guess(A, "Thor", true).unwrap();
    assert!(ev.contains(&GameEvent::Solved {
        player: A,
        turns: 1,
        assist_starts: true
    }));
    assert!(g.assist);
    // B is on turn, in assist mode, and can take hints until clues run out.
    let ev = g.hint(B).unwrap();
    assert_eq!(
        ev[0],
        GameEvent::Hinted {
            player: B,
            hint: "Is from space".into()
        }
    );
    g.hint(B).unwrap();
    assert_eq!(g.hint(B), Err(GameError::NoHintsLeft));
    // A solved, so A is skipped in the rotation.
    g.pass(B).unwrap();
    assert_eq!(g.current_player().user, C);
    g.pass(C).unwrap();
    assert_eq!(g.current_player().user, B);
}

#[test]
fn hints_are_locked_before_assist_mode() {
    let mut g = game(2);
    assert_eq!(g.hint(A), Err(GameError::AssistOnly));
}

#[test]
fn game_finishes_when_nobody_is_left_guessing() {
    let mut g = game(2);
    ask_and_answer(&mut g, A, B);
    g.guess(A, "Thor", true).unwrap();
    ask_and_answer(&mut g, B, A);
    let ev = g.guess(B, "Loki", true).unwrap();
    let Some(GameEvent::Finished { rows, ended_early }) = ev.last() else {
        panic!("{ev:?}")
    };
    assert!(!ended_early);
    assert_eq!(rows[0].user, A);
    assert!(rows.iter().all(|r| r.solved));
    assert!(g.finished);
    assert_eq!(g.ask(A, "?"), Err(GameError::Finished));
}

#[test]
fn giving_up_off_turn_keeps_the_turn_and_last_one_out_finishes() {
    let mut g = game(3);
    g.give_up(C).unwrap();
    assert_eq!(g.current_player().user, A);
    g.pass(A).unwrap();
    assert_eq!(g.current_player().user, B, "C is skipped");
    let ev = g.give_up(B).unwrap();
    assert!(matches!(
        ev.last(),
        Some(GameEvent::TurnStarted { player: A, .. })
    ));
    let ev = g.give_up(A).unwrap();
    assert!(matches!(ev.last(), Some(GameEvent::Finished { .. })));
}

#[test]
fn peek_hides_only_your_own_character() {
    let g = game(3);
    let seen: Vec<u64> = g
        .visible_to(Viewer::Player(B))
        .iter()
        .map(|p| p.user)
        .collect();
    assert_eq!(seen, [A, C]);
    assert_eq!(g.visible_to(Viewer::Spectator).len(), 3);
}

#[test]
fn deal_uses_a_different_deck_per_player_when_it_can() {
    let lib = builtin_library();
    let mut rng = StdRng::seed_from_u64(7);
    let pool: Vec<String> = ["marvel", "dc", "starwars"].map(String::from).to_vec();
    for _ in 0..20 {
        let hands = deal(&lib, &pool, 3, &mut rng).unwrap();
        let mut decks: Vec<_> = hands.iter().map(|h| h.deck_id.clone()).collect();
        decks.sort();
        decks.dedup();
        assert_eq!(decks.len(), 3);
        for h in &hands {
            assert!(h.character.clues.contains(&h.opening_clue));
        }
    }
}

#[test]
fn deal_skips_pulled_characters_and_fails_when_short() {
    let mut lib = builtin_library();
    let deck = lib.decks.iter_mut().find(|d| d.id == "marvel").unwrap();
    for c in deck.characters.iter_mut().skip(1) {
        c.obscure = true;
    }
    let keep = deck.characters[0].name.clone();
    let mut rng = StdRng::seed_from_u64(1);
    let pool = vec!["marvel".to_string()];
    let hands = deal(&lib, &pool, 1, &mut rng).unwrap();
    assert_eq!(hands[0].character.name, keep);
    assert!(deal(&lib, &pool, 2, &mut rng).is_none());
}

#[test]
fn tables_run_lobby_to_game_and_sweep_idle_ones() {
    let lib = builtin_library();
    let mut rng = StdRng::seed_from_u64(3);
    let mut t = Tables::default();
    t.open(CH, Lobby::new(A, "A".into(), Some("Game night".into())))
        .unwrap();
    assert!(matches!(
        t.open(CH, Lobby::new(B, "B".into(), None)),
        Err(GameError::GameAlreadyHere)
    ));
    assert_eq!(
        t.start(CH, A, &lib, &mut rng).err(),
        Some(GameError::NotEnoughPlayers)
    );
    t.lobby_mut(CH).unwrap().join(B, "B".into()).unwrap();
    assert_eq!(
        t.lobby_mut(CH).unwrap().join(B, "B".into()),
        Err(GameError::AlreadyJoined)
    );
    assert_eq!(
        t.start(CH, B, &lib, &mut rng).err(),
        Some(GameError::NotHost)
    );
    let (g, opening) = t.start(CH, A, &lib, &mut rng).unwrap();
    assert_eq!(g.players.len(), 2);
    assert_eq!(
        opening,
        GameEvent::TurnStarted {
            player: A,
            turn: 1,
            assist: false
        }
    );
    assert!(t.sweep(Duration::from_secs(60)).is_empty());
}

#[tokio::test(start_paused = true)]
async fn sweep_removes_idle_tables() {
    let mut t = Tables::default();
    t.open(CH, Lobby::new(A, "A".into(), None)).unwrap();
    tokio::time::advance(Duration::from_secs(120)).await;
    let gone = t.sweep(Duration::from_secs(60));
    assert_eq!(gone.len(), 1);
    assert!(t.get(CH).is_none());
}

#[test]
fn lobby_host_passes_on_when_host_leaves() {
    let mut l = Lobby::new(A, "A".into(), None);
    l.join(B, "B".into()).unwrap();
    assert!(!l.leave(A).unwrap());
    assert_eq!(l.host, B);
    assert!(l.leave(B).unwrap());
}
