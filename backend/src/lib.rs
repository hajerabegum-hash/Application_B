use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use axum::{
    body::Body,
    extract::{Path, State},
    http::{header, Request, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{delete, get, patch, post, put},
    Extension, Json, Router,
};
use chrono::{Duration, Utc};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};
use sqlx::{sqlite::SqlitePoolOptions, FromRow, SqlitePool};
use std::{str::FromStr, sync::Arc};
use thiserror::Error;
use tower_http::{cors::CorsLayer, trace::TraceLayer};
use uuid::Uuid;

#[derive(Clone)]
struct AppState {
    pool: SqlitePool,
    secret: Arc<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Claims {
    sub: String,
    username: String,
    role: String,
    exp: usize,
}

#[derive(Debug, Error)]
pub enum AppError {
    #[error("{0}")]
    Message(StatusCode, String),
    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("Internal error: {0}")]
    Internal(String),
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            Self::Message(status, message) => (status, message),
            Self::Database(error) => {
                eprintln!("database request failed: {error}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Database operation failed".to_owned(),
                )
            }
            Self::Internal(error) => {
                eprintln!("request failed: {error}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Internal server error".to_owned(),
                )
            }
        };
        (status, Json(serde_json::json!({ "error": message }))).into_response()
    }
}

type ApiResult<T> = Result<T, AppError>;

fn fail(status: StatusCode, message: impl Into<String>) -> AppError {
    AppError::Message(status, message.into())
}

fn validate_text(value: &str, label: &str) -> ApiResult<()> {
    if value.trim().is_empty() {
        return Err(fail(
            StatusCode::BAD_REQUEST,
            format!("{label} cannot be empty"),
        ));
    }
    if value.len() > 2000 {
        return Err(fail(
            StatusCode::BAD_REQUEST,
            format!("{label} is too long"),
        ));
    }
    Ok(())
}

fn hash_password(password: &str) -> Result<String, String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|error| error.to_string())
}

pub async fn connect_database(
    database_url: &str,
) -> Result<SqlitePool, Box<dyn std::error::Error>> {
    let options = sqlx::sqlite::SqliteConnectOptions::from_str(database_url)?
        .create_if_missing(true)
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await?;
    sqlx::migrate!("./migrations").run(&pool).await?;
    Ok(pool)
}

pub fn build_router(pool: SqlitePool, secret: String) -> Router {
    let state = AppState {
        pool,
        secret: Arc::new(secret),
    };

    let protected = Router::new()
        .route("/auth/me", get(auth_me))
        .route("/stats", get(dashboard_stats))
        .route("/users", get(list_users))
        .route("/rooms", get(list_rooms).post(create_room))
        .route(
            "/rooms/{id}",
            get(get_room).put(update_room).delete(delete_room),
        )
        .route("/rooms/{id}/tables", get(list_tables).post(create_table))
        .route("/tables/{id}", put(update_table).delete(delete_table))
        .route("/tables/{id}/seats", get(list_seats).post(create_seat))
        .route("/seats/{id}", put(update_seat).delete(delete_seat))
        .route("/tasks", get(list_tasks).post(create_task))
        .route(
            "/tasks/{id}",
            get(get_task).put(update_task).delete(delete_task),
        )
        .route("/tasks/{id}/status", patch(update_task_status))
        .route(
            "/tasks/{id}/subtasks",
            get(list_subtasks).post(create_subtask),
        )
        .route("/subtasks/{id}/complete", patch(complete_subtask))
        .route("/subtasks/{id}", delete(delete_subtask))
        .route("/rooms/{id}/floor-plan", get(get_floor_plan))
        .route_layer(middleware::from_fn_with_state(state.clone(), authenticate));

    Router::new()
        .route(
            "/api/health",
            get(|| async { Json(serde_json::json!({"status":"ok"})) }),
        )
        .route("/api/auth/login", post(login))
        .nest("/api", protected)
        .with_state(state)
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
}

async fn authenticate(
    State(state): State<AppState>,
    mut request: Request<Body>,
    next: Next,
) -> Result<Response, AppError> {
    let token = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .ok_or_else(|| fail(StatusCode::UNAUTHORIZED, "Bearer token required"))?;
    let claims = decode::<Claims>(
        token,
        &DecodingKey::from_secret(state.secret.as_bytes()),
        &Validation::default(),
    )
    .map_err(|_| fail(StatusCode::UNAUTHORIZED, "Invalid or expired token"))?
    .claims;
    request.extensions_mut().insert(claims);
    Ok(next.run(request).await)
}

fn require_admin(user: &Claims) -> ApiResult<()> {
    if user.role != "admin" {
        return Err(fail(StatusCode::FORBIDDEN, "Administrator access required"));
    }
    Ok(())
}

#[derive(Deserialize)]
struct LoginRequest {
    username: String,
    password: String,
}

#[derive(Serialize)]
struct LoginResponse {
    token: String,
    user: UserView,
}

#[derive(Serialize, Deserialize, FromRow, Clone)]
struct UserView {
    id: String,
    username: String,
    role: String,
}

async fn login(
    State(state): State<AppState>,
    Json(payload): Json<LoginRequest>,
) -> ApiResult<Json<LoginResponse>> {
    let row = sqlx::query_as::<_, (String, String, String, String)>(
        "SELECT id, username, role, password_hash FROM users WHERE username = ?",
    )
    .bind(payload.username.trim())
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| fail(StatusCode::UNAUTHORIZED, "Invalid username or password"))?;
    let parsed =
        PasswordHash::new(&row.3).map_err(|error| AppError::Internal(error.to_string()))?;
    if Argon2::default()
        .verify_password(payload.password.as_bytes(), &parsed)
        .is_err()
    {
        return Err(fail(
            StatusCode::UNAUTHORIZED,
            "Invalid username or password",
        ));
    }

    let claims = Claims {
        sub: row.0.clone(),
        username: row.1.clone(),
        role: row.2.clone(),
        exp: (Utc::now() + Duration::hours(12)).timestamp() as usize,
    };
    let token = encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(state.secret.as_bytes()),
    )
    .map_err(|error| AppError::Internal(error.to_string()))?;
    Ok(Json(LoginResponse {
        token,
        user: UserView {
            id: row.0,
            username: row.1,
            role: row.2,
        },
    }))
}

async fn auth_me(Extension(user): Extension<Claims>) -> Json<UserView> {
    Json(UserView {
        id: user.sub,
        username: user.username,
        role: user.role,
    })
}

#[derive(Serialize)]
struct DashboardStats {
    rooms: i64,
    tables: i64,
    seats: i64,
    tasks: i64,
    completed_tasks: i64,
    pending_tasks: i64,
}

async fn dashboard_stats(
    State(state): State<AppState>,
    Extension(user): Extension<Claims>,
) -> ApiResult<Json<DashboardStats>> {
    let rooms = sqlx::query_scalar("SELECT COUNT(*) FROM rooms")
        .fetch_one(&state.pool)
        .await?;
    let tables = sqlx::query_scalar("SELECT COUNT(*) FROM tables")
        .fetch_one(&state.pool)
        .await?;
    let seats = sqlx::query_scalar("SELECT COUNT(*) FROM seats")
        .fetch_one(&state.pool)
        .await?;
    let tasks = if user.role == "admin" {
        let query = format!("{TASK_SELECT} ORDER BY t.created_at DESC");
        sqlx::query_as::<_, TaskView>(&query)
            .fetch_all(&state.pool)
            .await?
    } else {
        let query = format!("{TASK_SELECT} WHERE (t.assignment_type = 'individual' AND t.seat_id IN (SELECT id FROM seats WHERE user_id = ?)) OR (t.assignment_type = 'group' AND t.table_id IN (SELECT s.table_id FROM seats s WHERE s.user_id = ?)) ORDER BY t.created_at DESC");
        sqlx::query_as::<_, TaskView>(&query)
            .bind(&user.sub)
            .bind(&user.sub)
            .fetch_all(&state.pool)
            .await?
    };
    Ok(Json(DashboardStats {
        rooms,
        tables,
        seats,
        tasks: tasks.len() as i64,
        completed_tasks: tasks.iter().filter(|task| task.status == "done").count() as i64,
        pending_tasks: tasks.iter().filter(|task| task.status == "todo").count() as i64,
    }))
}

async fn list_users(
    State(state): State<AppState>,
    Extension(user): Extension<Claims>,
) -> ApiResult<Json<Vec<UserView>>> {
    require_admin(&user)?;
    let users =
        sqlx::query_as::<_, UserView>("SELECT id, username, role FROM users ORDER BY username")
            .fetch_all(&state.pool)
            .await?;
    Ok(Json(users))
}

#[derive(Serialize, Deserialize, FromRow, Clone)]
struct Room {
    id: String,
    name: String,
    description: String,
    created_at: String,
}

#[derive(Deserialize)]
struct RoomInput {
    name: String,
    description: Option<String>,
}

async fn list_rooms(State(state): State<AppState>) -> ApiResult<Json<Vec<Room>>> {
    Ok(Json(
        sqlx::query_as::<_, Room>(
            "SELECT id, name, description, created_at FROM rooms ORDER BY name",
        )
        .fetch_all(&state.pool)
        .await?,
    ))
}

async fn get_room(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult<Json<Room>> {
    let room = sqlx::query_as::<_, Room>(
        "SELECT id, name, description, created_at FROM rooms WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| fail(StatusCode::NOT_FOUND, "Room not found"))?;
    Ok(Json(room))
}

async fn create_room(
    State(state): State<AppState>,
    Extension(user): Extension<Claims>,
    Json(input): Json<RoomInput>,
) -> ApiResult<(StatusCode, Json<Room>)> {
    require_admin(&user)?;
    validate_text(&input.name, "Room name")?;
    let id = Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO rooms (id, name, description) VALUES (?, ?, ?)")
        .bind(&id)
        .bind(input.name.trim())
        .bind(input.description.unwrap_or_default().trim())
        .execute(&state.pool)
        .await
        .map_err(map_constraint)?;
    Ok((
        StatusCode::CREATED,
        Json(get_room_row(&state.pool, &id).await?),
    ))
}

async fn update_room(
    State(state): State<AppState>,
    Extension(user): Extension<Claims>,
    Path(id): Path<String>,
    Json(input): Json<RoomInput>,
) -> ApiResult<Json<Room>> {
    require_admin(&user)?;
    validate_text(&input.name, "Room name")?;
    let result = sqlx::query("UPDATE rooms SET name = ?, description = ? WHERE id = ?")
        .bind(input.name.trim())
        .bind(input.description.unwrap_or_default().trim())
        .bind(&id)
        .execute(&state.pool)
        .await
        .map_err(map_constraint)?;
    if result.rows_affected() == 0 {
        return Err(fail(StatusCode::NOT_FOUND, "Room not found"));
    }
    Ok(Json(get_room_row(&state.pool, &id).await?))
}

async fn delete_room(
    State(state): State<AppState>,
    Extension(user): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    require_admin(&user)?;
    let dependencies: i64 = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM tables WHERE room_id = ?) OR EXISTS(SELECT 1 FROM tasks WHERE room_id = ?)",
    )
    .bind(&id)
    .bind(&id)
    .fetch_one(&state.pool)
    .await?;
    if dependencies != 0 {
        return Err(fail(
            StatusCode::CONFLICT,
            "Room cannot be deleted while it contains tables or tasks",
        ));
    }
    let result = sqlx::query("DELETE FROM rooms WHERE id = ?")
        .bind(id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(fail(StatusCode::NOT_FOUND, "Room not found"));
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn get_room_row(pool: &SqlitePool, id: &str) -> Result<Room, sqlx::Error> {
    sqlx::query_as::<_, Room>("SELECT id, name, description, created_at FROM rooms WHERE id = ?")
        .bind(id)
        .fetch_one(pool)
        .await
}

#[derive(Serialize, Deserialize, FromRow, Clone)]
struct TableView {
    id: String,
    room_id: String,
    name: String,
}

#[derive(Deserialize)]
struct TableInput {
    name: String,
    room_id: Option<String>,
}

async fn list_tables(
    State(state): State<AppState>,
    Path(room_id): Path<String>,
) -> ApiResult<Json<Vec<TableView>>> {
    Ok(Json(
        sqlx::query_as::<_, TableView>(
            "SELECT id, room_id, name FROM tables WHERE room_id = ? ORDER BY name",
        )
        .bind(room_id)
        .fetch_all(&state.pool)
        .await?,
    ))
}

async fn create_table(
    State(state): State<AppState>,
    Extension(user): Extension<Claims>,
    Path(room_id): Path<String>,
    Json(input): Json<TableInput>,
) -> ApiResult<(StatusCode, Json<TableView>)> {
    require_admin(&user)?;
    validate_text(&input.name, "Table name")?;
    let id = Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO tables (id, room_id, name) VALUES (?, ?, ?)")
        .bind(&id)
        .bind(room_id)
        .bind(input.name.trim())
        .execute(&state.pool)
        .await
        .map_err(map_constraint)?;
    let row = sqlx::query_as::<_, TableView>("SELECT id, room_id, name FROM tables WHERE id = ?")
        .bind(id)
        .fetch_one(&state.pool)
        .await?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update_table(
    State(state): State<AppState>,
    Extension(user): Extension<Claims>,
    Path(id): Path<String>,
    Json(input): Json<TableInput>,
) -> ApiResult<Json<TableView>> {
    require_admin(&user)?;
    validate_text(&input.name, "Table name")?;
    let result =
        sqlx::query("UPDATE tables SET name = ?, room_id = COALESCE(?, room_id) WHERE id = ?")
            .bind(input.name.trim())
            .bind(input.room_id)
            .bind(&id)
            .execute(&state.pool)
            .await
            .map_err(map_constraint)?;
    if result.rows_affected() == 0 {
        return Err(fail(StatusCode::NOT_FOUND, "Table not found"));
    }
    Ok(Json(
        sqlx::query_as::<_, TableView>("SELECT id, room_id, name FROM tables WHERE id = ?")
            .bind(id)
            .fetch_one(&state.pool)
            .await?,
    ))
}

async fn delete_table(
    State(state): State<AppState>,
    Extension(user): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    require_admin(&user)?;
    let dependencies: i64 = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM seats WHERE table_id = ?) OR EXISTS(SELECT 1 FROM tasks WHERE table_id = ?)",
    )
    .bind(&id)
    .bind(&id)
    .fetch_one(&state.pool)
    .await?;
    if dependencies != 0 {
        return Err(fail(
            StatusCode::CONFLICT,
            "Table cannot be deleted while it contains seats or tasks",
        ));
    }
    let result = sqlx::query("DELETE FROM tables WHERE id = ?")
        .bind(id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(fail(StatusCode::NOT_FOUND, "Table not found"));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, Deserialize, FromRow, Clone)]
struct SeatView {
    id: String,
    table_id: String,
    name: String,
    user_id: Option<String>,
    username: Option<String>,
}

#[derive(Deserialize)]
struct SeatInput {
    name: String,
    user_id: Option<String>,
}

const SEAT_SELECT: &str = "SELECT s.id, s.table_id, s.name, s.user_id, u.username FROM seats s LEFT JOIN users u ON u.id = s.user_id";

async fn list_seats(
    State(state): State<AppState>,
    Path(table_id): Path<String>,
) -> ApiResult<Json<Vec<SeatView>>> {
    let query = format!("{SEAT_SELECT} WHERE s.table_id = ? ORDER BY s.name");
    Ok(Json(
        sqlx::query_as::<_, SeatView>(&query)
            .bind(table_id)
            .fetch_all(&state.pool)
            .await?,
    ))
}

async fn create_seat(
    State(state): State<AppState>,
    Extension(user): Extension<Claims>,
    Path(table_id): Path<String>,
    Json(input): Json<SeatInput>,
) -> ApiResult<(StatusCode, Json<SeatView>)> {
    require_admin(&user)?;
    validate_text(&input.name, "Seat name")?;
    if let Some(user_id) = &input.user_id {
        ensure_regular_user(&state.pool, user_id).await?;
    }
    let id = Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO seats (id, table_id, name, user_id) VALUES (?, ?, ?, ?)")
        .bind(&id)
        .bind(table_id)
        .bind(input.name.trim())
        .bind(input.user_id)
        .execute(&state.pool)
        .await
        .map_err(map_constraint)?;
    let query = format!("{SEAT_SELECT} WHERE s.id = ?");
    Ok((
        StatusCode::CREATED,
        Json(
            sqlx::query_as::<_, SeatView>(&query)
                .bind(id)
                .fetch_one(&state.pool)
                .await?,
        ),
    ))
}

async fn update_seat(
    State(state): State<AppState>,
    Extension(user): Extension<Claims>,
    Path(id): Path<String>,
    Json(input): Json<SeatInput>,
) -> ApiResult<Json<SeatView>> {
    require_admin(&user)?;
    validate_text(&input.name, "Seat name")?;
    if let Some(user_id) = &input.user_id {
        ensure_regular_user(&state.pool, user_id).await?;
    }
    let result = sqlx::query("UPDATE seats SET name = ?, user_id = ? WHERE id = ?")
        .bind(input.name.trim())
        .bind(input.user_id)
        .bind(&id)
        .execute(&state.pool)
        .await
        .map_err(map_constraint)?;
    if result.rows_affected() == 0 {
        return Err(fail(StatusCode::NOT_FOUND, "Seat not found"));
    }
    let query = format!("{SEAT_SELECT} WHERE s.id = ?");
    Ok(Json(
        sqlx::query_as::<_, SeatView>(&query)
            .bind(id)
            .fetch_one(&state.pool)
            .await?,
    ))
}

async fn delete_seat(
    State(state): State<AppState>,
    Extension(user): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    require_admin(&user)?;
    let has_tasks: i64 = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM tasks WHERE seat_id = ?)")
        .bind(&id)
        .fetch_one(&state.pool)
        .await?;
    if has_tasks != 0 {
        return Err(fail(
            StatusCode::CONFLICT,
            "Seat cannot be deleted while individual tasks reference it",
        ));
    }
    let result = sqlx::query("DELETE FROM seats WHERE id = ?")
        .bind(id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(fail(StatusCode::NOT_FOUND, "Seat not found"));
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn ensure_regular_user(pool: &SqlitePool, user_id: &str) -> ApiResult<()> {
    let role = sqlx::query_scalar::<_, String>("SELECT role FROM users WHERE id = ?")
        .bind(user_id)
        .fetch_optional(pool)
        .await?;
    match role.as_deref() {
        Some("user") => Ok(()),
        Some(_) => Err(fail(
            StatusCode::BAD_REQUEST,
            "Seats can only be assigned to regular users",
        )),
        None => Err(fail(
            StatusCode::BAD_REQUEST,
            "Assigned user does not exist",
        )),
    }
}

#[derive(Serialize, Deserialize, FromRow, Clone)]
struct TaskView {
    id: String,
    title: String,
    description: String,
    status: String,
    room_id: String,
    assignment_type: String,
    table_id: Option<String>,
    seat_id: Option<String>,
    created_at: String,
    updated_at: String,
    assignment_name: String,
    completed_subtasks: i64,
    total_subtasks: i64,
}

const TASK_SELECT: &str = "SELECT t.id, t.title, t.description, t.status, t.room_id, t.assignment_type, t.table_id, t.seat_id, t.created_at, t.updated_at, COALESCE(tb.name, s.name, '') AS assignment_name, (SELECT COUNT(*) FROM subtasks st WHERE st.task_id = t.id AND st.completed = 1) AS completed_subtasks, (SELECT COUNT(*) FROM subtasks st WHERE st.task_id = t.id) AS total_subtasks FROM tasks t LEFT JOIN tables tb ON tb.id = t.table_id LEFT JOIN seats s ON s.id = t.seat_id";

#[derive(Deserialize)]
struct TaskInput {
    title: String,
    description: Option<String>,
    status: Option<String>,
    room_id: String,
    assignment_type: String,
    table_id: Option<String>,
    seat_id: Option<String>,
}

fn validate_status(status: &str) -> ApiResult<()> {
    if ["todo", "in_progress", "done"].contains(&status) {
        Ok(())
    } else {
        Err(fail(
            StatusCode::BAD_REQUEST,
            "Status must be todo, in_progress, or done",
        ))
    }
}

fn validate_assignment(input: &TaskInput) -> ApiResult<()> {
    let valid = match input.assignment_type.as_str() {
        "group" => input.table_id.is_some() && input.seat_id.is_none(),
        "individual" => input.seat_id.is_some() && input.table_id.is_none(),
        _ => false,
    };
    if valid {
        Ok(())
    } else {
        Err(fail(
            StatusCode::BAD_REQUEST,
            "Group tasks require table_id only; individual tasks require seat_id only",
        ))
    }
}

async fn validate_assignment_room(pool: &SqlitePool, input: &TaskInput) -> ApiResult<()> {
    let belongs_to_room = match input.assignment_type.as_str() {
        "group" => {
            sqlx::query_scalar::<_, i64>("SELECT EXISTS(SELECT 1 FROM tables WHERE id = ? AND room_id = ?)")
                .bind(input.table_id.as_deref().unwrap_or_default())
                .bind(&input.room_id)
                .fetch_one(pool)
                .await?
        }
        "individual" => {
            sqlx::query_scalar::<_, i64>("SELECT EXISTS(SELECT 1 FROM seats s JOIN tables t ON t.id = s.table_id WHERE s.id = ? AND t.room_id = ?)")
                .bind(input.seat_id.as_deref().unwrap_or_default())
                .bind(&input.room_id)
                .fetch_one(pool)
                .await?
        }
        _ => 0,
    };
    if belongs_to_room == 1 {
        Ok(())
    } else {
        Err(fail(
            StatusCode::BAD_REQUEST,
            "Task assignment must belong to the selected room",
        ))
    }
}

async fn list_tasks(
    State(state): State<AppState>,
    Extension(user): Extension<Claims>,
) -> ApiResult<Json<Vec<TaskView>>> {
    let query = if user.role == "admin" {
        format!("{TASK_SELECT} ORDER BY t.created_at DESC")
    } else {
        format!("{TASK_SELECT} WHERE (t.assignment_type = 'individual' AND t.seat_id IN (SELECT id FROM seats WHERE user_id = ?)) OR (t.assignment_type = 'group' AND t.table_id IN (SELECT s.table_id FROM seats s WHERE s.user_id = ?)) ORDER BY t.created_at DESC")
    };
    let tasks = if user.role == "admin" {
        sqlx::query_as::<_, TaskView>(&query)
            .fetch_all(&state.pool)
            .await?
    } else {
        sqlx::query_as::<_, TaskView>(&query)
            .bind(&user.sub)
            .bind(&user.sub)
            .fetch_all(&state.pool)
            .await?
    };
    Ok(Json(tasks))
}

async fn get_task(
    State(state): State<AppState>,
    Extension(user): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResult<Json<TaskView>> {
    let task = fetch_task(&state.pool, &id).await?;
    ensure_can_access_task(&state.pool, &user, &task).await?;
    Ok(Json(task))
}

async fn fetch_task(pool: &SqlitePool, id: &str) -> ApiResult<TaskView> {
    let query = format!("{TASK_SELECT} WHERE t.id = ?");
    sqlx::query_as::<_, TaskView>(&query)
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| fail(StatusCode::NOT_FOUND, "Task not found"))
}

async fn ensure_can_access_task(
    pool: &SqlitePool,
    user: &Claims,
    task: &TaskView,
) -> ApiResult<()> {
    if user.role == "admin" {
        return Ok(());
    }
    let authorized: i64 = if task.assignment_type == "individual" {
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM seats WHERE id = ? AND user_id = ?)")
            .bind(task.seat_id.as_deref().unwrap_or_default())
            .bind(&user.sub)
            .fetch_one(pool)
            .await?
    } else {
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM seats WHERE table_id = ? AND user_id = ?)")
            .bind(task.table_id.as_deref().unwrap_or_default())
            .bind(&user.sub)
            .fetch_one(pool)
            .await?
    };
    if authorized == 1 {
        Ok(())
    } else {
        Err(fail(
            StatusCode::FORBIDDEN,
            "You are not assigned to this task",
        ))
    }
}

async fn create_task(
    State(state): State<AppState>,
    Extension(user): Extension<Claims>,
    Json(input): Json<TaskInput>,
) -> ApiResult<(StatusCode, Json<TaskView>)> {
    require_admin(&user)?;
    validate_text(&input.title, "Task title")?;
    validate_assignment(&input)?;
    validate_assignment_room(&state.pool, &input).await?;
    if let Some(status) = &input.status {
        validate_status(status)?;
    }
    let id = Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO tasks (id, title, description, status, room_id, assignment_type, table_id, seat_id) VALUES (?, ?, ?, ?, ?, ?, ?, ?)")
        .bind(&id).bind(input.title.trim()).bind(input.description.unwrap_or_default().trim())
        .bind(input.status.unwrap_or_else(|| "todo".to_owned())).bind(input.room_id).bind(input.assignment_type)
        .bind(input.table_id).bind(input.seat_id).execute(&state.pool).await.map_err(map_constraint)?;
    Ok((
        StatusCode::CREATED,
        Json(fetch_task(&state.pool, &id).await?),
    ))
}

async fn update_task(
    State(state): State<AppState>,
    Extension(user): Extension<Claims>,
    Path(id): Path<String>,
    Json(input): Json<TaskInput>,
) -> ApiResult<Json<TaskView>> {
    require_admin(&user)?;
    validate_text(&input.title, "Task title")?;
    validate_assignment(&input)?;
    validate_assignment_room(&state.pool, &input).await?;
    if let Some(status) = &input.status {
        validate_status(status)?;
    }
    let result = sqlx::query("UPDATE tasks SET title = ?, description = ?, status = ?, room_id = ?, assignment_type = ?, table_id = ?, seat_id = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?")
        .bind(input.title.trim()).bind(input.description.unwrap_or_default().trim())
        .bind(input.status.unwrap_or_else(|| "todo".to_owned())).bind(input.room_id).bind(input.assignment_type)
        .bind(input.table_id).bind(input.seat_id).bind(&id).execute(&state.pool).await.map_err(map_constraint)?;
    if result.rows_affected() == 0 {
        return Err(fail(StatusCode::NOT_FOUND, "Task not found"));
    }
    Ok(Json(fetch_task(&state.pool, &id).await?))
}

#[derive(Deserialize)]
struct StatusInput {
    status: String,
}

async fn update_task_status(
    State(state): State<AppState>,
    Extension(user): Extension<Claims>,
    Path(id): Path<String>,
    Json(input): Json<StatusInput>,
) -> ApiResult<Json<TaskView>> {
    validate_status(&input.status)?;
    let task = fetch_task(&state.pool, &id).await?;
    ensure_can_access_task(&state.pool, &user, &task).await?;
    sqlx::query("UPDATE tasks SET status = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?")
        .bind(input.status).bind(&id).execute(&state.pool).await?;
    Ok(Json(fetch_task(&state.pool, &id).await?))
}

async fn delete_task(
    State(state): State<AppState>,
    Extension(user): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    require_admin(&user)?;
    let result = sqlx::query("DELETE FROM tasks WHERE id = ?")
        .bind(id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(fail(StatusCode::NOT_FOUND, "Task not found"));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, Deserialize, FromRow, Clone)]
struct Subtask {
    id: String,
    task_id: String,
    title: String,
    description: String,
    completed: bool,
}

#[derive(Deserialize)]
struct SubtaskInput {
    title: String,
    description: Option<String>,
}

async fn list_subtasks(
    State(state): State<AppState>,
    Extension(user): Extension<Claims>,
    Path(task_id): Path<String>,
) -> ApiResult<Json<Vec<Subtask>>> {
    let task = fetch_task(&state.pool, &task_id).await?;
    ensure_can_access_task(&state.pool, &user, &task).await?;
    let rows = sqlx::query_as::<_, Subtask>("SELECT id, task_id, title, description, completed FROM subtasks WHERE task_id = ? ORDER BY created_at")
        .bind(task_id).fetch_all(&state.pool).await?;
    Ok(Json(rows))
}

async fn create_subtask(
    State(state): State<AppState>,
    Extension(user): Extension<Claims>,
    Path(task_id): Path<String>,
    Json(input): Json<SubtaskInput>,
) -> ApiResult<(StatusCode, Json<Subtask>)> {
    require_admin(&user)?;
    validate_text(&input.title, "Subtask title")?;
    fetch_task(&state.pool, &task_id).await?;
    let id = Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO subtasks (id, task_id, title, description) VALUES (?, ?, ?, ?)")
        .bind(&id)
        .bind(task_id)
        .bind(input.title.trim())
        .bind(input.description.unwrap_or_default().trim())
        .execute(&state.pool)
        .await?;
    let row = sqlx::query_as::<_, Subtask>(
        "SELECT id, task_id, title, description, completed FROM subtasks WHERE id = ?",
    )
    .bind(id)
    .fetch_one(&state.pool)
    .await?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn complete_subtask(
    State(state): State<AppState>,
    Extension(user): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResult<Json<Subtask>> {
    let row = sqlx::query_as::<_, Subtask>(
        "SELECT id, task_id, title, description, completed FROM subtasks WHERE id = ?",
    )
    .bind(&id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| fail(StatusCode::NOT_FOUND, "Subtask not found"))?;
    let task = fetch_task(&state.pool, &row.task_id).await?;
    ensure_can_access_task(&state.pool, &user, &task).await?;
    sqlx::query("UPDATE subtasks SET completed = 1 WHERE id = ?")
        .bind(&id)
        .execute(&state.pool)
        .await?;
    Ok(Json(
        sqlx::query_as::<_, Subtask>(
            "SELECT id, task_id, title, description, completed FROM subtasks WHERE id = ?",
        )
        .bind(id)
        .fetch_one(&state.pool)
        .await?,
    ))
}

async fn delete_subtask(
    State(state): State<AppState>,
    Extension(user): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    require_admin(&user)?;
    let result = sqlx::query("DELETE FROM subtasks WHERE id = ?")
        .bind(id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(fail(StatusCode::NOT_FOUND, "Subtask not found"));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize)]
struct FloorSeat {
    id: String,
    name: String,
    username: Option<String>,
    tasks: Vec<TaskView>,
}

#[derive(Serialize)]
struct FloorTable {
    id: String,
    name: String,
    tasks: Vec<TaskView>,
    seats: Vec<FloorSeat>,
}

#[derive(Serialize)]
struct FloorPlan {
    room: Room,
    tables: Vec<FloorTable>,
}

async fn get_floor_plan(
    State(state): State<AppState>,
    Extension(user): Extension<Claims>,
    Path(room_id): Path<String>,
) -> ApiResult<Json<FloorPlan>> {
    let room = sqlx::query_as::<_, Room>(
        "SELECT id, name, description, created_at FROM rooms WHERE id = ?",
    )
    .bind(&room_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| fail(StatusCode::NOT_FOUND, "Room not found"))?;
    let tables = sqlx::query_as::<_, TableView>(
        "SELECT id, room_id, name FROM tables WHERE room_id = ? ORDER BY name",
    )
    .bind(&room_id)
    .fetch_all(&state.pool)
    .await?;
    let all_tasks = if user.role == "admin" {
        let query = format!("{TASK_SELECT} WHERE t.room_id = ? ORDER BY t.created_at DESC");
        sqlx::query_as::<_, TaskView>(&query)
            .bind(&room_id)
            .fetch_all(&state.pool)
            .await?
    } else {
        let query = format!("{TASK_SELECT} WHERE t.room_id = ? AND ((t.assignment_type = 'individual' AND t.seat_id IN (SELECT id FROM seats WHERE user_id = ?)) OR (t.assignment_type = 'group' AND t.table_id IN (SELECT table_id FROM seats WHERE user_id = ?))) ORDER BY t.created_at DESC");
        sqlx::query_as::<_, TaskView>(&query)
            .bind(&room_id)
            .bind(&user.sub)
            .bind(&user.sub)
            .fetch_all(&state.pool)
            .await?
    };
    let mut result = Vec::new();
    for table in tables {
        let table_tasks = all_tasks
            .iter()
            .filter(|task| task.table_id.as_deref() == Some(&table.id))
            .cloned()
            .collect();
        let seats = sqlx::query_as::<_, SeatView>(&format!(
            "{SEAT_SELECT} WHERE s.table_id = ? ORDER BY s.name"
        ))
        .bind(&table.id)
        .fetch_all(&state.pool)
        .await?;
        let seat_views = seats
            .into_iter()
            .map(|seat| {
                let tasks = all_tasks
                    .iter()
                    .filter(|task| task.seat_id.as_deref() == Some(&seat.id))
                    .cloned()
                    .collect();
                FloorSeat {
                    id: seat.id,
                    name: seat.name,
                    username: seat.username,
                    tasks,
                }
            })
            .collect();
        result.push(FloorTable {
            id: table.id,
            name: table.name,
            tasks: table_tasks,
            seats: seat_views,
        });
    }
    Ok(Json(FloorPlan {
        room,
        tables: result,
    }))
}

fn map_constraint(error: sqlx::Error) -> AppError {
    if let sqlx::Error::Database(database) = &error {
        if database.is_unique_violation() {
            return fail(
                StatusCode::CONFLICT,
                "A record with the same name or assignment already exists",
            );
        }
        if database.is_foreign_key_violation() {
            return fail(
                StatusCode::BAD_REQUEST,
                "Referenced room, table, seat, or user does not exist",
            );
        }
    }
    AppError::Database(error)
}

pub async fn seed_database(pool: &SqlitePool) -> Result<(), Box<dyn std::error::Error>> {
    let mut tx = pool.begin().await?;
    let admin_id = ensure_user(&mut tx, "admin", "Admin@123", "admin").await?;
    let user1_id = ensure_user(&mut tx, "user1", "User@123", "user").await?;
    let user2_id = ensure_user(&mut tx, "user2", "User@123", "user").await?;
    let room_id = ensure_room(&mut tx, "Room A", "Seeded classroom").await?;
    let table_a = ensure_table(&mut tx, &room_id, "Table A").await?;
    let table_b = ensure_table(&mut tx, &room_id, "Table B").await?;
    let seat_a1 = ensure_seat(&mut tx, &table_a, "Seat A1", Some(&user1_id)).await?;
    let _seat_a2 = ensure_seat(&mut tx, &table_a, "Seat A2", None).await?;
    let seat_b1 = ensure_seat(&mut tx, &table_b, "Seat B1", Some(&user2_id)).await?;
    let _seat_b2 = ensure_seat(&mut tx, &table_b, "Seat B2", None).await?;
    let group_id = ensure_task(
        &mut tx,
        &room_id,
        "Complete Group Project",
        "Group project for Table A",
        "group",
        Some(&table_a),
        None,
    )
    .await?;
    let individual_id = ensure_task(
        &mut tx,
        &room_id,
        "Complete Individual Assignment",
        "Individual work for Seat A1",
        "individual",
        None,
        Some(&seat_a1),
    )
    .await?;
    ensure_subtask(&mut tx, &group_id, "Plan the project").await?;
    ensure_subtask(&mut tx, &group_id, "Present the results").await?;
    ensure_subtask(&mut tx, &individual_id, "Research the topic").await?;
    ensure_subtask(&mut tx, &individual_id, "Write the assignment").await?;
    let _ = (admin_id, seat_b1);
    tx.commit().await?;
    Ok(())
}

async fn ensure_user(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    username: &str,
    password: &str,
    role: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    if let Some(id) = sqlx::query_scalar::<_, String>("SELECT id FROM users WHERE username = ?")
        .bind(username)
        .fetch_optional(&mut **tx)
        .await?
    {
        return Ok(id);
    }
    let id = Uuid::new_v4().to_string();
    let hash = hash_password(password).map_err(|error| std::io::Error::other(error.to_string()))?;
    sqlx::query("INSERT INTO users (id, username, password_hash, role) VALUES (?, ?, ?, ?)")
        .bind(&id)
        .bind(username)
        .bind(hash)
        .bind(role)
        .execute(&mut **tx)
        .await?;
    Ok(id)
}

async fn ensure_room(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    name: &str,
    description: &str,
) -> Result<String, sqlx::Error> {
    if let Some(id) = sqlx::query_scalar::<_, String>("SELECT id FROM rooms WHERE name = ?")
        .bind(name)
        .fetch_optional(&mut **tx)
        .await?
    {
        return Ok(id);
    }
    let id = Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO rooms (id, name, description) VALUES (?, ?, ?)")
        .bind(&id)
        .bind(name)
        .bind(description)
        .execute(&mut **tx)
        .await?;
    Ok(id)
}

async fn ensure_table(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    room_id: &str,
    name: &str,
) -> Result<String, sqlx::Error> {
    if let Some(id) =
        sqlx::query_scalar::<_, String>("SELECT id FROM tables WHERE room_id = ? AND name = ?")
            .bind(room_id)
            .bind(name)
            .fetch_optional(&mut **tx)
            .await?
    {
        return Ok(id);
    }
    let id = Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO tables (id, room_id, name) VALUES (?, ?, ?)")
        .bind(&id)
        .bind(room_id)
        .bind(name)
        .execute(&mut **tx)
        .await?;
    Ok(id)
}

async fn ensure_seat(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    table_id: &str,
    name: &str,
    user_id: Option<&str>,
) -> Result<String, sqlx::Error> {
    if let Some(id) =
        sqlx::query_scalar::<_, String>("SELECT id FROM seats WHERE table_id = ? AND name = ?")
            .bind(table_id)
            .bind(name)
            .fetch_optional(&mut **tx)
            .await?
    {
        if let Some(uid) = user_id {
            sqlx::query(
                "UPDATE seats SET user_id = ? WHERE id = ? AND (user_id IS NULL OR user_id = ?)",
            )
            .bind(uid)
            .bind(&id)
            .bind(uid)
            .execute(&mut **tx)
            .await?;
        }
        return Ok(id);
    }
    let id = Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO seats (id, table_id, name, user_id) VALUES (?, ?, ?, ?)")
        .bind(&id)
        .bind(table_id)
        .bind(name)
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
    Ok(id)
}

async fn ensure_task(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    room_id: &str,
    title: &str,
    description: &str,
    assignment: &str,
    table_id: Option<&str>,
    seat_id: Option<&str>,
) -> Result<String, sqlx::Error> {
    if let Some(id) = sqlx::query_scalar::<_, String>(
        "SELECT id FROM tasks WHERE room_id = ? AND title = ? AND assignment_type = ? AND table_id IS ? AND seat_id IS ?",
    )
        .bind(room_id)
        .bind(title)
        .bind(assignment)
        .bind(table_id)
        .bind(seat_id)
        .fetch_optional(&mut **tx)
        .await?
    {
        return Ok(id);
    }
    let id = Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO tasks (id, title, description, room_id, assignment_type, table_id, seat_id) VALUES (?, ?, ?, ?, ?, ?, ?)")
        .bind(&id).bind(title).bind(description).bind(room_id).bind(assignment).bind(table_id).bind(seat_id).execute(&mut **tx).await?;
    Ok(id)
}

async fn ensure_subtask(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    task_id: &str,
    title: &str,
) -> Result<(), sqlx::Error> {
    let exists: i64 =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM subtasks WHERE task_id = ? AND title = ?)")
            .bind(task_id)
            .bind(title)
            .fetch_one(&mut **tx)
            .await?;
    if exists == 0 {
        sqlx::query("INSERT INTO subtasks (id, task_id, title) VALUES (?, ?, ?)")
            .bind(Uuid::new_v4().to_string())
            .bind(task_id)
            .bind(title)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, http::Request};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    async fn memory_pool() -> SqlitePool {
        let options = sqlx::sqlite::SqliteConnectOptions::from_str("sqlite::memory:")
            .unwrap()
            .foreign_keys(true);
        SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .unwrap()
    }

    async fn test_app() -> (Router, SqlitePool) {
        let pool = memory_pool().await;
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        seed_database(&pool).await.unwrap();
        (build_router(pool.clone(), "test-secret".to_owned()), pool)
    }

    async fn token(app: &Router, username: &str, password: &str) -> String {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/auth/login")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::json!({"username": username, "password": password}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()["token"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    async fn send(
        app: &Router,
        method: &str,
        uri: &str,
        token: Option<&str>,
        body: Option<serde_json::Value>,
    ) -> Response {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(token) = token {
            builder = builder.header("authorization", format!("Bearer {token}"));
        }
        if body.is_some() {
            builder = builder.header("content-type", "application/json");
        }
        app.clone()
            .oneshot(
                builder
                    .body(Body::from(
                        body.map(|value| value.to_string()).unwrap_or_default(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap()
    }

    #[test]
    fn rejects_invalid_task_assignment_shapes() {
        let group = TaskInput {
            title: "x".into(),
            description: None,
            status: None,
            room_id: "r".into(),
            assignment_type: "group".into(),
            table_id: Some("t".into()),
            seat_id: Some("s".into()),
        };
        let individual = TaskInput {
            assignment_type: "individual".into(),
            table_id: None,
            seat_id: None,
            ..group
        };
        assert!(validate_assignment(&individual).is_err());
    }

    #[test]
    fn only_supported_statuses_are_accepted() {
        assert!(validate_status("todo").is_ok());
        assert!(validate_status("in_progress").is_ok());
        assert!(validate_status("done").is_ok());
        assert!(validate_status("complete").is_err());
    }

    #[tokio::test]
    async fn database_relationships_prevent_unsafe_room_delete() {
        let pool = memory_pool().await;
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        sqlx::query("INSERT INTO rooms (id, name) VALUES ('r', 'Room')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO tables (id, room_id, name) VALUES ('t', 'r', 'Table')")
            .execute(&pool)
            .await
            .unwrap();
        assert!(sqlx::query("DELETE FROM rooms WHERE id = 'r'")
            .execute(&pool)
            .await
            .is_err());
    }

    #[tokio::test]
    async fn seed_command_is_repeatable() {
        let pool = memory_pool().await;
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        seed_database(&pool).await.unwrap();
        seed_database(&pool).await.unwrap();
        let tasks: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM tasks")
            .fetch_one(&pool)
            .await
            .unwrap();
        let subtasks: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM subtasks")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(tasks, 2);
        assert_eq!(subtasks, 4);
    }

    #[tokio::test]
    async fn admin_can_create_room_through_api() {
        let (app, _) = test_app().await;
        let admin = token(&app, "admin", "Admin@123").await;
        let response = send(
            &app,
            "POST",
            "/api/rooms",
            Some(&admin),
            Some(serde_json::json!({"name":"Science Lab","description":"Project room"})),
        )
        .await;
        assert_eq!(response.status(), StatusCode::CREATED);
    }

    #[tokio::test]
    async fn regular_user_cannot_create_room() {
        let (app, _) = test_app().await;
        let user = token(&app, "user1", "User@123").await;
        let response = send(
            &app,
            "POST",
            "/api/rooms",
            Some(&user),
            Some(serde_json::json!({"name":"Forbidden"})),
        )
        .await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn assigned_user_can_update_individual_task_status() {
        let (app, pool) = test_app().await;
        let user = token(&app, "user1", "User@123").await;
        let id: String = sqlx::query_scalar(
            "SELECT id FROM tasks WHERE title = 'Complete Individual Assignment'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let response = send(
            &app,
            "PATCH",
            &format!("/api/tasks/{id}/status"),
            Some(&user),
            Some(serde_json::json!({"status":"done"})),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let status: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id = ?")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(status, "done");
    }

    #[tokio::test]
    async fn unrelated_user_cannot_update_individual_task() {
        let (app, pool) = test_app().await;
        let user = token(&app, "user2", "User@123").await;
        let id: String = sqlx::query_scalar(
            "SELECT id FROM tasks WHERE title = 'Complete Individual Assignment'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let response = send(
            &app,
            "PATCH",
            &format!("/api/tasks/{id}/status"),
            Some(&user),
            Some(serde_json::json!({"status":"done"})),
        )
        .await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn group_permission_and_subtask_state_persist_independently() {
        let (app, pool) = test_app().await;
        let user = token(&app, "user1", "User@123").await;
        let task_id: String =
            sqlx::query_scalar("SELECT id FROM tasks WHERE title = 'Complete Group Project'")
                .fetch_one(&pool)
                .await
                .unwrap();
        let subtask_id: String =
            sqlx::query_scalar("SELECT id FROM subtasks WHERE task_id = ? LIMIT 1")
                .bind(&task_id)
                .fetch_one(&pool)
                .await
                .unwrap();
        let response = send(
            &app,
            "PATCH",
            &format!("/api/subtasks/{subtask_id}/complete"),
            Some(&user),
            None,
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let completed: i64 = sqlx::query_scalar("SELECT completed FROM subtasks WHERE id = ?")
            .bind(&subtask_id)
            .fetch_one(&pool)
            .await
            .unwrap();
        let task_status: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id = ?")
            .bind(&task_id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(completed, 1);
        assert_eq!(task_status, "todo");
        let reloaded = fetch_task(&pool, &task_id).await.unwrap();
        assert_eq!(reloaded.completed_subtasks, 1);
        assert_eq!(reloaded.total_subtasks, 2);
    }

    #[tokio::test]
    async fn invalid_login_and_invalid_status_are_rejected() {
        let (app, _) = test_app().await;
        let bad_login = send(
            &app,
            "POST",
            "/api/auth/login",
            None,
            Some(serde_json::json!({"username":"admin","password":"wrong"})),
        )
        .await;
        assert_eq!(bad_login.status(), StatusCode::UNAUTHORIZED);
        let admin = token(&app, "admin", "Admin@123").await;
        let id = "not-a-real-task";
        let response = send(
            &app,
            "PATCH",
            &format!("/api/tasks/{id}/status"),
            Some(&admin),
            Some(serde_json::json!({"status":"blocked"})),
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }
}
