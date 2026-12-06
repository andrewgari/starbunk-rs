use crate::assignment::{Assignment, AssignmentError};
use rand::seq::SliceRandom;
use rand::Rng;
use serenity::all::UserId;
use std::collections::HashSet;

/// Random derangement over `participants` (N >= 2): nobody gifts themselves,
/// everyone gives exactly once and receives exactly once.
///
/// Uses rejection sampling over uniform shuffles (expected ~e attempts), so
/// every derangement is equally likely.
pub fn derange<R: Rng>(
    participants: &[UserId],
    rng: &mut R,
) -> Result<Vec<Assignment>, AssignmentError> {
    if participants.len() < 2 {
        return Err(AssignmentError::NotEnoughParticipants);
    }
    let unique: HashSet<_> = participants.iter().collect();
    if unique.len() != participants.len() {
        return Err(AssignmentError::DuplicateParticipants);
    }
    let mut recipients = participants.to_vec();
    loop {
        recipients.shuffle(rng);
        if participants.iter().zip(&recipients).all(|(g, r)| g != r) {
            return Ok(participants
                .iter()
                .zip(&recipients)
                .map(|(&gifter, &recipient)| Assignment { gifter, recipient })
                .collect());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{rngs::StdRng, SeedableRng};

    fn ids(n: u64) -> Vec<UserId> {
        (1..=n).map(UserId::new).collect()
    }

    fn assert_valid(participants: &[UserId], out: &[Assignment]) {
        assert_eq!(out.len(), participants.len(), "one assignment per giver");
        let mut gifters: Vec<_> = out.iter().map(|a| a.gifter).collect();
        let mut recips: Vec<_> = out.iter().map(|a| a.recipient).collect();
        gifters.sort();
        recips.sort();
        let mut expected = participants.to_vec();
        expected.sort();
        assert_eq!(gifters, expected, "each gives exactly once");
        assert_eq!(recips, expected, "each receives exactly once");
        for a in out {
            assert_ne!(a.gifter, a.recipient, "self-gift for {}", a.gifter);
        }
    }

    #[test]
    fn derangement_property_holds_across_many_seeds_and_sizes() {
        for n in 2..=12u64 {
            let p = ids(n);
            for seed in 0..200u64 {
                let mut rng = StdRng::seed_from_u64(seed);
                let out = derange(&p, &mut rng).expect("N>=2 must succeed");
                assert_valid(&p, &out);
            }
        }
    }

    #[test]
    fn two_participants_swap() {
        let p = ids(2);
        let mut rng = StdRng::seed_from_u64(7);
        let out = derange(&p, &mut rng).expect("N=2 must succeed");
        assert_valid(&p, &out);
    }

    #[test]
    fn different_seeds_give_different_pairings() {
        let p = ids(8);
        let mut seen = std::collections::HashSet::new();
        for seed in 0..50u64 {
            let mut rng = StdRng::seed_from_u64(seed);
            let out = derange(&p, &mut rng).expect("ok");
            // Sort by giver so we compare pairings, not output order.
            let mut pairing: Vec<_> = out.iter().map(|a| (a.gifter, a.recipient)).collect();
            pairing.sort_by_key(|(g, _)| *g);
            seen.insert(pairing);
        }
        assert!(seen.len() > 1, "derangement is not random");
    }

    #[test]
    fn fewer_than_two_is_rejected() {
        let mut rng = StdRng::seed_from_u64(1);
        assert_eq!(
            derange(&[], &mut rng),
            Err(AssignmentError::NotEnoughParticipants)
        );
        assert_eq!(
            derange(&ids(1), &mut rng),
            Err(AssignmentError::NotEnoughParticipants)
        );
    }

    #[test]
    fn duplicates_are_rejected() {
        let mut rng = StdRng::seed_from_u64(1);
        let dup = vec![UserId::new(1), UserId::new(2), UserId::new(1)];
        assert_eq!(
            derange(&dup, &mut rng),
            Err(AssignmentError::DuplicateParticipants)
        );
    }
}
