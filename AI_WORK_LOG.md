# AI Work Log

> Developer completion note: replace bracketed placeholders with the actual tools, prompts, corrections, and verification environment used for your submission. Do not claim tool use or learning that did not occur.

## AI tools used

- Copilot SDK in VS Code; [developer: record the model/version shown by your environment].

## How AI assisted

- Helped outline the Rust API, SQLite relationships, authentication and authorization boundaries, React UI structure, and CI workflow.
- Generated an initial implementation that was then compiled, reviewed, and adjusted based on actual validation results.
- [Developer: add or remove details to match your process.]

## Representative prompts

1. “Design an Axum and SQLx SQLite API for rooms, tables, seats, and tasks with role-based access enforced by the Rust backend.”
2. “Build a React TypeScript classroom dashboard that reads task status and subtask progress from a persisted API.”

## AI-generated result corrected or rejected

- An initial frontend draft used an always-true condition for displaying subtask creation controls. It was corrected so only administrators see those controls; the Rust API independently enforces permissions for every mutation.
- [Developer: record any other correction only if it happened.]

## Testing and verification

- Frontend: `npm ci`, `npm run build`, and `npm audit` completed successfully on Windows; the build generated the Vite production bundle and audit reported zero vulnerabilities.
- Rust formatting: `cargo fmt --all -- --check` passed.
- Rust build: `cargo check --locked` passed after installing Visual Studio 2022 Build Tools C++ workload and Windows SDK.
- Backend seed: migrations and repeatable seed data completed with `cargo run --locked -- seed`.
- Backend tests: `cargo test --locked` passed all 10 tests, including authorization, seed repeatability, relationships, invalid input, and persisted subtask state.
- Runtime: Axum API started successfully at `http://127.0.0.1:3000`, health endpoint responded `{"status":"ok"}`, and administrator login returned a JWT.
- Frontend: `npm ci`, `npm run build`, and `npm audit` passed with zero vulnerabilities. The Vite server started at `http://127.0.0.1:5173`, and browser login loaded the seeded admin dashboard.

## Rust concepts practiced

- [Developer: add the Rust concepts you personally learned or reinforced, such as ownership/borrowing, async handlers, typed results, SQLx transactions, or Axum extractors.]
