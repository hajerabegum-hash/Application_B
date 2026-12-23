# AI Work Log

## Tools used

- Copilot SDK in VS Code for codebase inspection, editing, and review.
- Rust/Cargo for formatting, compilation, and backend tests; SQLx with SQLite for persistence and migrations.
- npm/Vite/TypeScript for frontend production-build verification.

## Planning and approach

1. Inspected Application B's Rust auth, seed, migrations, tests, React API usage, CI, and existing documentation.
2. Traced the failed-login path to the repeatable seed helper: an existing sample username was reused without repairing an outdated password hash or seat assignment.
3. Added regression coverage, made seeding restore the documented development sample state, and added guarded auto-seeding for an empty development database.
4. Updated the run instructions, limitations, acceptance checks, work log, and CI formatting validation.

## Representative prompts

1. “Audit Application B's Rust authentication and seed flow, fix the sign-in failure without hardcoded production secrets, and make the fictional sample accounts authenticate reproducibly.”
2. “Verify the admin/user authorization, task/subtask persistence rule, Kanban/floor-plan data flow, and provide setup commands and acceptance documentation.”

## Corrected issue

- Re-running the development seed previously kept an existing sample account's stale password hash and could leave its user assigned to a different seat. The seed now restores the sample password hash and role, revokes sessions for reset sample accounts, and reassigns the seeded users to their documented seats. A regression test covers successful login and seat repair after reseeding.

## Rust concepts applied

- Ownership and borrowing for Axum extractors, SQLx queries, and transaction-scoped seed helpers.
- `Result`-based error propagation for database operations and startup configuration.
- Async Axum handlers and SQLx queries, with blocking password hashing delegated via `spawn_blocking`.
- SQLx transactions, migrations, SQLite foreign keys, and integration tests against isolated in-memory databases.
- Backend authorization checks using role and seat/table assignment data rather than relying on frontend visibility.

## Verification

- `cargo fmt --all -- --check`: passed.
- `cargo check --locked`: passed after the seed and auto-seed changes.
- `npm run build`: passed.
- `cargo test --locked`: the pre-change suite passed all 17 tests. After adding regression tests, Rust compiled the updated test target, but Windows Security blocked executing the rebuilt test binary (OS error 225); a retry then failed to link because that executable could not be opened. No security settings were changed.
