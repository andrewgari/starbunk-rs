## [Unreleased] — feat/headcase-bot

### Added
- New `headcase` crate: a hidden-character guessing game bot. `/headcase new|join|leave|start`,
  `ask` with Yes / No / Sort of / Not sure buttons (other players only), `guess`, `pass`, assist
  mode after the first solve (`hint`, Answer in words modal), `giveup`, `end`, `decks`, `help`.
- `/headcase peek` (ephemeral): players see everyone else's character, others see all.
- Private spectator thread per game (`invitable: false`): full board plus every question, answer
  and guess live; only spectators are added; no mentions; archived and locked (or deleted) at the end.
- `/headcase solo` in DMs, answered by the shared `starbunk::llm` registry (`HEADCASE_LLM_TIER`).
- `/headcase-admin` (Manage Server): decks, characters, clues, obscure flag, bundles, JSON import
  and export. Library in Postgres JSONB (`headcase_decks`, `headcase_bundles`), seeded from
  `crates/headcase/decks/default.json` (8 decks, 4 bundles); in-memory fallback without `DATABASE_URL`.
- Idle table sweeper (`HEADCASE_IDLE_MINUTES`, default 120).
- Tests: rules, catalog edits, librarian, solo, admin commands, engine flow against a recording
  outbox, and `#[ignore]`d Postgres store tests (pass against Postgres 16).
- DevOps registration: `docker/docker-compose.yml`, `docker/Dockerfile`, `ci.yml`, `main.yml`,
  `AGENTS.md`, `.env.example`; wiki page `bots/Headcase.md`.

### Not included
- `docker/docker-compose.tower.yml` (production) is unchanged.
- One PR instead of the tests-first / implementation split in AGENTS.md.
