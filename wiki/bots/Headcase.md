# Headcase

> Hidden-character guessing game. Everyone at the table can see who you are, except you.
> **Status: playable, in review** (`feat/headcase-bot`).

## How a game goes

1. `/headcase new [decks]` opens a table in the channel (a bundle or deck name; default is every
   deck). Players press **Join**; anyone else can press **Spectate**. The host presses **Start**.
2. Each player is dealt a hidden character, from a different deck when the pool has enough
   decks, and gets one opening clue posted in the channel.
3. `/headcase peek` (ephemeral): a player sees everyone else's character and clues, never their own.
   A non-player sees everything.
4. On your turn: `/headcase ask <question>` posts the question with **Yes / No / Sort of / Not sure**
   buttons that only the other players can press. Once it's answered, `/headcase guess <name>` or
   `/headcase pass` ends the turn. Guesses match names and aliases, ignoring case, accents and
   filler words.
5. When someone solves it, the rest keep going in **assist mode**: open questions, an
   **Answer in words** button, and `/headcase hint` for another clue. `/headcase giveup` drops out.
6. When everyone has solved or given up, the channel gets the full reveal and the spectator thread
   is archived and locked (or deleted with `HEADCASE_DELETE_THREADS=true`).

`/headcase end` (host or Manage Server) ends a table early. Tables idle for
`HEADCASE_IDLE_MINUTES` (default 120) are closed automatically.

## The spectator board

Spectators see what every player is trying to guess; players don't.

- At the deal the bot opens a **private thread** (`invitable: false`) under the game channel and
  posts every character with all its clues, then every question, answer, wrong guess, hint and
  solve as it happens.
- Only spectators are added (queued ones at the deal, later ones via **Spectate** or
  `/headcase spectate`). Players are refused. The thread never contains `<@id>` mentions, because
  mentioning a user in a private thread adds them to it.
- The game channel never names a player's character until that player has guessed it (other
  players could already see it with peek), and the final reveal comes at the end.
- **Discord limitation:** members with Manage Threads or Administrator can open any private
  thread. A server admin who wants to play should use a non-admin account, or just not open the
  thread.
- If the bot can't create the thread, the game still runs and spectators use `/headcase peek`.

## Solo mode

`/headcase solo [decks]` deals one character and continues in DMs. Ask yes/no questions in
plain text and the LLM answers them from the character and its clues; type a guess as
`guess <name>` (or `is it <name>?`). `skip`, `hint`, `assist`, `giveup` and `help` work too.
Guesses are checked locally first, then the LLM judges near-misses. Without an LLM configured the
game still deals, but questions get a reply saying no LLM is set up (`hint` still works).

## Admin: decks and bundles

`/headcase-admin` is visible to members with **Manage Server** by default and re-checked on use.

| Subcommand | Does |
|---|---|
| `deck-save <name> [blurb]` | Create a deck, or update its description |
| `deck-delete <deck>` | Delete a deck (and drop it from bundles) |
| `deck-show <deck>` | List its characters and clues (spoilers, ephemeral) |
| `character-add <deck> <name> <clues> [aliases]` | Add a character; clues and aliases separated by `;` |
| `character-remove <deck> <character>` | Remove a character |
| `clue-add <deck> <character> <clue>` | Add an obvious clue |
| `obscure <deck> <character> [pulled]` | Pull a too-obscure character from deals, or put it back |
| `bundle-save <name> <decks>` | Create or replace a bundle (deck names or ids, `,` or `;`) |
| `bundle-delete <bundle>` | Delete a bundle |
| `import <file>` | Merge a JSON library (max 1 MB); same-id decks and bundles are replaced |
| `export` | Download the whole library as JSON |

JSON shape (the built-in library is `crates/headcase/decks/default.json`, 8 decks and 4 bundles):

```json
{ "decks": [ { "id": "marvel", "name": "Marvel movies", "blurb": "…",
               "chars": [ { "id": "thor", "name": "Thor", "aliases": ["Thor Odinson"],
                            "clues": ["Is a god", "Wields a hammer"], "obscure": false } ] } ],
  "bundles": [ { "id": "game-night", "name": "Game night", "decks": ["marvel", "dc"] } ] }
```

## Storage

With `DATABASE_URL` set, decks and bundles live in Postgres as JSONB rows in `headcase_decks` and
`headcase_bundles`, created with `CREATE TABLE IF NOT EXISTS` at startup (no sqlx migrations
directory, so it doesn't share ragtime's `_sqlx_migrations` history). An empty library is seeded
from the built-in decks unless `HEADCASE_SEED=false`. Without `DATABASE_URL` the bot runs on an
in-memory copy of the built-in library and admin edits are lost on restart. Games themselves are
in memory; a restart ends any table in progress.

## Setup

**Discord application:** scopes `bot` and `applications.commands`. Turn on the **Message Content**
intent in the Developer Portal (the shared `run_bot` requests it). Gateway intents used:
`GUILD_MESSAGES | MESSAGE_CONTENT | GUILDS | DIRECT_MESSAGES`.

**Channel permissions:** View Channel, Send Messages, Create Private Threads, Send Messages in
Threads, Manage Threads (to lock or delete the board at the end), Attach Files (export).

Commands are registered globally on `ready`, so a new deploy can take a while to show them.

## Environment Variables

| Variable | Required | Description |
|---|---|---|
| `DISCORD_TOKEN` | yes | Bot token. Compose maps it from `HEADCASE_TOKEN`, falling back to `STARBUNK_TOKEN`. |
| `DATABASE_URL` | no | Postgres for the deck library. Unset: in-memory built-in library. |
| `HEADCASE_SEED` | no | Seed an empty library from the built-in decks (default `true`). |
| `HEADCASE_DELETE_THREADS` | no | Delete the spectator thread at game end instead of archiving and locking it. |
| `HEADCASE_IDLE_MINUTES` | no | Close untouched tables after this many minutes (default `120`, minimum `5`). |
| `HEADCASE_LLM_TIER` | no | `high`, `medium` (default) or `low` tier for solo answers. The repo's default low tier is an embedding model, so it isn't the default. |
| `OPENAI_*`, `ANTHROPIC_*`, `GOOGLE_*`, `OLLAMA_*`, `LLM_TIER_*` | no | Shared LLM provider settings — see `starbunk::llm`. |
| `RUST_LOG` / `VERBOSE` / `OTEL_EXPORTER_OTLP_ENDPOINT` | no | Standard telemetry settings. |

`docker/docker-compose.tower.yml` and the Deployment page don't list Headcase yet; add it there when
you're ready to run it on Tower.

## Code map

| Module | Contents |
|---|---|
| `catalog` | `Character`, `Deck`, `Bundle`, `Library`, admin edits, JSON import |
| `game` | Discord-free table rules: `Lobby`, `Game`, turns, `GameEvent`, dealing, guess matching |
| `solo` | DM input parsing, `Oracle` trait, `LlmOracle`, `SoloGame` |
| `store` | `CatalogStore` (Postgres / memory) and `Librarian` (live library + persistence) |
| `bot` | `Engine` (Discord-free orchestration over an `Outbox`), renderers, slash commands, serenity handler and outbox |

## Tests

`cargo test -p headcase` covers rules, catalog edits, solo parsing, admin commands and the full
table flow against a recording outbox (`tests/engine_flow.rs`: players never added to the
thread, no mentions in it, no spoilers in the channel). The Postgres store tests are
`#[ignore]`d like ragtime's:

```bash
DATABASE_URL=postgres://starbunk:starbunk@localhost:5432/starbunk_memory \
    cargo test -p headcase -- --ignored
```
