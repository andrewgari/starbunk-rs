//! Dealing hidden characters.

use crate::catalog::{Character, Library};
use rand::seq::SliceRandom;
use rand::Rng;
use std::collections::HashSet;

/// One player's hidden character and the clue everyone sees at the start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hand {
    pub deck_id: String,
    pub deck_name: String,
    pub character: Character,
    pub opening_clue: String,
}

/// Deal `count` distinct characters from `deck_ids`.
///
/// Decks are shuffled and player *i* draws from deck *i mod n* first, so with
/// enough decks every player gets a different deck. Pulled (obscure)
/// characters are never dealt. Returns `None` if the pool can't cover
/// `count` players.
pub fn deal<R: Rng + ?Sized>(
    library: &Library,
    deck_ids: &[String],
    count: usize,
    rng: &mut R,
) -> Option<Vec<Hand>> {
    let mut decks: Vec<_> = deck_ids
        .iter()
        .filter_map(|id| library.deck(id))
        .filter(|d| d.playable().next().is_some())
        .collect();
    decks.dedup_by(|a, b| a.id == b.id);
    if decks.is_empty() || count == 0 {
        return None;
    }
    decks.shuffle(rng);
    let mut used: HashSet<(String, String)> = HashSet::new();
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let start = i % decks.len();
        let order = decks[start..].iter().chain(decks[..start].iter());
        let mut pick = None;
        for deck in order {
            let free: Vec<_> = deck
                .playable()
                .filter(|c| !used.contains(&(deck.id.clone(), c.id.clone())))
                .collect();
            if let Some(c) = free.choose(rng) {
                pick = Some((*deck, (*c).clone()));
                break;
            }
        }
        let (deck, character) = pick?;
        used.insert((deck.id.clone(), character.id.clone()));
        let opening_clue = character
            .clues
            .choose(rng)
            .cloned()
            .unwrap_or_else(|| "No clue on file for this one".to_string());
        out.push(Hand {
            deck_id: deck.id.clone(),
            deck_name: deck.name.clone(),
            character,
            opening_clue,
        });
    }
    Some(out)
}
