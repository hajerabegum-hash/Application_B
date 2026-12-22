# Rust Rooms, Tasks and Floor Plan Manager

A full-stack classroom/project management application. The Rust API is the authority for authentication, access control, validation, and all database operations. The React client renders persisted data and sends changes back to the API.

## Architecture

- **Backend:** Axum routes and handlers, Tokio runtime, SQLx queries/migrations, SQLite persistence, Argon2 password hashes, and signed 12-hour JWT bearer tokens.
- **Frontend:** React + TypeScript + Vite, Tailwind CSS, Axios, React Router, and Lucide icons.
- **Authorization:** Every protected request authenticates a JWT. Admin-only operations check the account role in Rust. Regular-user task access is checked against the user's seat assignment; group tasks are allowed to users seated at the assigned table.
- **Synchronization:** Kanban status changes call the API and are persisted in SQLite. The floor plan uses the same task rows and subtask counts as Kanban. Reloading either view fetches fresh database state.

## Database schema

`backend/migrations/0001_init.sql` creates:

| Table | Main relationships and constraints |
|---|---|
| `users` | Unique username, Argon2 hash, role limited to `admin` or `user` |
| `rooms` | Unique room name and creation timestamp |
| `tables` | Belongs to a room; table name unique within its room |
| `seats` | Belongs to a table; optional unique regular-user assignment; seat name unique within table |
| `tasks` | Belongs to a room and either one table (`group`) or one seat (`individual`); status constrained to `todo`, `in_progress`, or `done` |
| `subtasks` | Belongs to a task; completion stored independently from parent status |

Foreign keys use restrictive deletion where removing a parent could orphan classroom data. Deleting a task cascades to its subtasks. Supporting indexes cover room/table/seat/task lookup paths.

## Prerequisites

- Rust stable toolchain and Cargo
- Node.js 22+ and npm

## Setup and run

Commands below assume the repository root.

1. Copy `backend/.env.example` to `backend/.env`. Change `JWT_SECRET` to a long, random value outside local development.
2. From `backend`, run migrations and seed the sample data:

   ```powershell
   cd backend
   cargo run -- seed
   ```

   The application applies SQLx migrations automatically at startup; the `seed` command inserts sample rows transactionally and is repeatable.
3. Start the API in one terminal:

   ```powershell
   cd backend
   cargo run
   ```

   Default API address: `http://127.0.0.1:3000`.
4. Install and start the frontend in another terminal:

   ```powershell
   cd frontend
   npm install
   npm run dev
   ```

   Open `http://127.0.0.1:5173`. To use another API base URL, set `VITE_API_URL` before starting Vite (default: `http://127.0.0.1:3000/api`).

SQLite data is written to `backend/classroom.db` by default. Override with `DATABASE_URL`, for example `sqlite://classroom.db`.

## Sample accounts

| Role | Username | Password |
|---|---|---|
| Administrator | `admin` | `Admin@123` |
| Regular user | `user1` | `User@123` |
| Regular user | `user2` | `User@123` |

These are fictional development credentials. Do not use them in a deployed environment.

Seeded room: Room A, with Table A and Table B, two seats at each table, user1 assigned to Seat A1, user2 assigned to Seat B1, a group task for Table A, an individual task for Seat A1, and sample subtasks.

## Tests

```powershell
cd backend
cargo test
```

The backend tests cover input/state validation, restrictive relationships, admin room creation, denial of regular-user room creation, own-seat task updates, unrelated-seat denial, and persisted task/subtask independence and progress counts. Tests create isolated in-memory SQLite databases.

```powershell
cd frontend
npm ci
npm run build
```

## API reference

All routes except health and login require `Authorization: Bearer <token>`. JSON errors use `{"error":"..."}`.

| Method | Path | Access / purpose |
|---|---|---|
| `POST` | `/api/auth/login` | Public; accepts `{ "username", "password" }`, returns token and user |
| `GET` | `/api/auth/me` | Authenticated account |
| `GET` | `/api/stats` | Workspace room/table/seat totals and caller-visible task counts |
| `GET` | `/api/users` | Admin user list (for seat assignment) |
| `GET`, `POST` | `/api/rooms` | List rooms; admin creates |
| `GET`, `PUT`, `DELETE` | `/api/rooms/:id` | Read room; admin updates/deletes safely |
| `GET`, `POST` | `/api/rooms/:id/tables` | List tables; admin creates |
| `PUT`, `DELETE` | `/api/tables/:id` | Admin updates/deletes safely |
| `GET`, `POST` | `/api/tables/:id/seats` | List seats; admin creates |
| `PUT`, `DELETE` | `/api/seats/:id` | Admin edits, assigns, or deletes safely |
| `GET`, `POST` | `/api/tasks` | List visible tasks; admin creates |
| `GET`, `PUT`, `DELETE` | `/api/tasks/:id` | Read visible task; admin edits/deletes |
| `PATCH` | `/api/tasks/:id/status` | Admin or assigned regular user changes status |
| `GET`, `POST` | `/api/tasks/:id/subtasks` | View visible subtasks; admin creates |
| `PATCH` | `/api/subtasks/:id/complete` | Assigned user or admin completes subtask |
| `DELETE` | `/api/subtasks/:id` | Admin deletes |
| `GET` | `/api/rooms/:id/floor-plan` | Room layout and only tasks visible to the caller |
| `GET` | `/api/health` | Health check |

Task assignment payloads require `assignment_type: "group"` with `table_id` and no `seat_id`, or `assignment_type: "individual"` with `seat_id` and no `table_id`. Status values are `todo`, `in_progress`, and `done`. Successful creates return `201`, safe deletes return `204`; invalid input returns `400`, missing resources `404`, unauthenticated requests `401`, and forbidden operations `403`.

## Roles and completion rules

- Administrators manage all rooms, tables, seats, users' seat assignments, tasks, and subtasks.
- A regular user sees individual tasks assigned to their seat, and group tasks assigned to any table where they hold a seat. Rust checks this permission again before every task/subtask mutation; frontend controls are not trusted as authorization.
- A task's status is independent of its subtasks. A task may be marked Done even when some subtasks remain incomplete, and completing all subtasks does not automatically change the parent task. Progress is `completed_subtasks / total_subtasks`; a task with no subtasks displays 0%.

## CI

`.github/workflows/ci.yml` checks out the project, installs stable Rust and Node, runs `cargo check --locked` and `cargo test --locked`, installs frontend dependencies with `npm ci`, and runs the TypeScript/Vite production build. A failed step fails the workflow.

## Acceptance checklist

- [x] Rust/Axum/SQLx SQLite backend and React/TypeScript/Vite frontend
- [x] Password hashing, signed bearer token authentication, and backend role/assignment authorization
- [x] Room, table, seat, task, subtask, and floor-plan API routes
- [x] Repeatable sample seed data and documented credentials
- [x] Persisted Kanban task status and shared floor-plan data
- [x] Task and subtask completion are independent; progress is calculated from stored subtasks
- [x] Automated backend authorization, validation, relationship, and persistence tests
- [x] GitHub Actions CI workflow

## Known limitations

- The interface provides room, table, seat, task, and status/subtask workflows; edit/delete routes exist in the API, but the client currently focuses on creation, assignment, and status progression rather than exposing every destructive/edit operation.
- Dashboard activity chart data is illustrative UI rather than historical analytics; its totals and status breakdown use current API data.
- The application has no account-registration, password-reset, or user-creation endpoint. Initial regular accounts are created by the seed command.
- JWTs expire after 12 hours; logout clears the token in this browser, and there is no server-side token revocation list.

## Security considerations

Use a unique, high-entropy `JWT_SECRET` in deployment and keep `.env` out of source control. Serve the API and frontend over HTTPS, restrict CORS to the deployment origin, use production-grade secret storage, rotate seeded passwords, and consider adding rate limiting, token revocation, password policy enforcement, and audit logging before production use. Seed credentials are for local assessment only.
