use classroom_manager::{build_router, connect_database, seed_database};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    let database_url =
        std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite://classroom.db".to_owned());
    let pool = connect_database(&database_url).await?;

    if std::env::args().any(|arg| arg == "seed") {
        seed_database(&pool).await?;
        println!("Seed data is ready.");
        return Ok(());
    }

    let secret = std::env::var("JWT_SECRET")
        .unwrap_or_else(|_| "development-only-change-me-before-deployment".to_owned());
    let app = build_router(pool, secret);
    let address = std::env::var("SERVER_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".to_owned());
    let listener = tokio::net::TcpListener::bind(&address).await?;
    println!("API listening on http://{address}");
    axum::serve(listener, app).await?;
    Ok(())
}
