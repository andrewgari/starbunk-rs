# RatBot

> Rat-themed SecretRat bot — organises the guild's "Ratmas" gift exchange.

## Goals & Purpose

RatBot manages **Ratmas**, a rat-themed SecretRat event for the guild.
It handles sign-ups, randomly pairs gifters with recipients, notifies
participants, and keeps the guild informed with themed announcements.
A key feature is the **Anonymous DM Chat**, which allows participants to message their SecretRat or their Giftee without revealing their identity.

This bot is not a generic trigger/response bot. Its sole purpose is running
the Ratmas SecretRat exchange with maximum rat energy.

## Commands

Since users interact with Ratmas via emoji reactions and DMs, slash commands are reserved entirely for Admins to manage the event.

| Command | Description | Permission |
|---|---|---|
| `/ratmas init [channel]` | Starts a new Ratmas event. The bot posts a themed signup message in the specified channel (or current channel) and adds a 🐀 reaction. | Admin Role |
| `/ratmas status` | Shows how many users have signed up so far (counts reactions on the active message). | Admin Role |
| `/ratmas assign` | Closes sign-ups, removes the bot's reaction to stop new signups, performs the SecretRat randomization, and sends a DM to each participant with their recipient. | Admin Role |
| `/ratmas cancel` | Cancels the active event (useful if started by mistake). | Admin Role |

## Anonymous DM Workflow

Participants can chat anonymously with their SecretRat or their Giftee directly through the bot's DMs.
To solve the ambiguity of whether a user is trying to reply to their SecretRat or send a message to their assigned Giftee, the bot uses an interactive prompt flow:

1. User **A** sends a plain text DM to the bot: `"Did you want the blue one or the red one?"`
2. The bot replies to **A** with a message containing two buttons:
   - `[ Send to your Giftee ]`
   - `[ Send to your SecretRat ]`
3. If **A** clicks `[ Send to your Giftee ]`, user **B** receives a DM:
   `"🐀 Message from your SecretRat: Did you want the blue one or the red one?"`
   *(Plus a small footer explaining they can reply by just messaging the bot).*
4. If user **B** wants to reply to **A**, they send a DM to the bot. The bot prompts **B** with the same two buttons. **B** clicks `[ Send to your SecretRat ]`, and **A** receives:
   `"🐀 Message from your Giftee: Blue please!"`

This ensures that the "response" flow doesn't accidentally break the typical use case, as the user always explicitly chooses the destination for every message.

## Ratmas Workflow / Assignment Logic

1. **Sign-up Phase:** Admin runs `/ratmas init`. Guild members opt-in by reacting to the initialization message with the 🐀 emoji.
2. **Assignment Phase:** Admin runs `/ratmas assign`. The bot randomly assigns participants. It uses a derangement algorithm (or cycle) to ensure no self-assignments.
3. **Notification Phase:** The bot DMs each user their target.
4. **Active Event Phase:** The Anonymous DM Workflow is active until the event is explicitly closed/re-initialized for the next year.

## Architecture & Database

**Entry point:** `crates/ratbot/src/main.rs` → `crates/ratbot/src/lib.rs::run()`
**Framework:** `starbunk::run_bot` + `src/shared/discord::MessageService`

Since Postgres is standard for the workspace (`sqlx`), state is persisted across restarts using two simple tables:

**`ratmas_events`**
- `id` (UUID, primary key)
- `guild_id` (BIGINT)
- `signup_message_id` (BIGINT) — To listen for reaction events.
- `signup_channel_id` (BIGINT)
- `status` (VARCHAR) — `open`, `closed`, or `cancelled`.
- `created_at` (TIMESTAMPTZ)

**`ratmas_assignments`**
- `event_id` (UUID, foreign key)
- `gifter_user_id` (BIGINT)
- `recipient_user_id` (BIGINT)

## Dependencies & Configuration

- **Gateway intents:** `GUILD_MESSAGES | MESSAGE_CONTENT | GUILD_MESSAGE_REACTIONS | DIRECT_MESSAGES`

**Environment Variables:**
| Env Var | Purpose |
|---|---|
| `DATABASE_URL` | Postgres database connection string (for `sqlx`). |
| `RATMAS_ADMIN_ROLE_ID` | Restricts the `/ratmas` slash commands. |
| `RATMAS_ANNOUNCEMENT_CHANNEL_ID` | *(Optional)* Default channel for the bot to post initialization/announcements. |

## Edge Cases

- **Self-Assignment:** A participant must never be assigned themselves.
- **Odd Participant Counts:** Handled gracefully by creating a single large cycle of all participants, guaranteeing everyone gives one and gets one.
- **Duplicate Sign-ups:** Deduplicated based on `user_id`.
- **Bot Interactions:** The bot ignores other bots attempting to sign up.
- **DM Failures:** If a user has DMs disabled, the bot should log a warning or notify the admin running the assign command.

## Observability & Metrics

RatBot integrates with the OpenTelemetry and tracing pipeline. Logs and metrics are fully structured:

- **Logs**: Delineated by process with `bot = "ratbot"`, `guild = %guild_id`, `user_id = %user_id`. Major lifecycle actions (init, assign), DM routes, and errors are logged at the `INFO` or `ERROR` level.
- **Metrics**: Standard `bot.errors` (counter) and potentially `ratmas.signups.total` or `ratmas.messages.routed`.

## Testing

- Unit tests for the randomization logic / derangement algorithm should live in `crates/ratbot/src/`.
- TDD workflows must ensure the assignment logic and the anonymous DM routing (sender -> receiver mapping) are thoroughly tested before Discord API integration.

## See Also

- [[../infrastructure/Architecture|Architecture]]
- [[BlueBot|BlueBot]] — another bot in the same monorepo

## Ratmas restart: role-based two-phase flow (in progress, TDD PR 1)

> Status: tests + stubs only (`crates/ratbot/src/ratmas/`); implementation lands in PR 2.
> This supersedes the reaction-based sign-up described above once implemented.

**Participants** are guild members holding the role `ratmas-<current year>` (year computed at
runtime). An admin assigns the role by hand; the bot never creates it.

1. **Registry:** `/ratmas start` (Manage Guild) DMs every role member a button that opens a modal
   asking for their Amazon wishlist URL. Submitting saves it keyed by (year, user id); resubmitting
   overwrites. Storage is persistent (survives restart).
2. **Assignment:** `/ratmas assign` (Manage Guild) computes a random derangement (N >= 2, no
   self-gift, each gives once and receives once) over *registered* participants, persists it, and
   DMs each giver their recipient's name and wishlist. Refused if assignments already exist for the
   year. The admin's reply is ephemeral and never reveals a pairing; DM failures are listed (giver
   only) in that summary without aborting.

Token: `DISCORD_TOKEN`. Non-goals: budgets, exclusions, reroll, web UI.

Test map: `ratmas::interaction` (offline interaction-boundary: start DMs role members a wishlist button, modal submit saves, assign replies ephemerally), `ratmas::derangement` (property over many seeds), `ratmas::registry` (save/overwrite/
restart), `ratmas::assign` (refusal, DMs, lost-role exclusion, no-leak admin reply incl. `<@id>`/`<@!id>`), `ratmas::permission`, `ratmas::year`.
E2E: `crates/e2e/suites/ratbot.json` (slash commands/DMs/modals are not drivable by the runner).

## Ratmas R2: permanent @ratmas role + toggle

- Participation = holding the permanent `@ratmas` role (`role_id` in `config/ratmas.yml`; path via `RATMAS_CONFIG_PATH`). Config holds ids only (`year`, `timezone`, `guild_id`, `role_id`, `signup_channel_id`, `mod_channel_id`, `event_category_id`); the bot refuses to start on zero ids. The shipped example has zero ids.
- `/ratmas post` posts the signup message with one button `ratmas_toggle:<year>`. The ephemeral reply carries `ratmas_leave:<year>` / `ratmas_rejoin:<year>` and the wishlist button on the "in" reply. Decision uses `interaction.member.roles`; leave/rejoin are idempotent; a stale-year id replies "This Ratmas has ended."; role API failure replies `ROLE_FAILED` and logs ERROR with role id and bot/role positions.
- Lockout: until the scheduler lands (R3), `Assigned` is derived from "assignments exist"; the toggle refuses removal then.
- `/ratmas assign` draws every role holder; wishlist is optional.
- Strings live in `crates/ratbot/src/ratmas/copy.rs`.
- Deploy: named volume `starbunk-ratbot-data:/app/data`, `RATMAS_DATA_PATH=/app/data/ratmas.json`, config mounted read-only at `/app/config/ratmas.yml`.
