use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use pranata::auth::session::{SessionClock, SystemClock};
use pranata::config::{self, MigrationConfig, ResidentData};
use pranata::http::client_ip;
use pranata::media::LocalStorage;
use pranata::population::{access::Mode, import::SheetReader, state};
use pranata::region_codes::VillageCode;
use pranata::village::{self, InitError, SetupChoices};
use pranata::{AppState, Config, HashLimiter, access, auth, db, jobs, openapi};
use std::{net::SocketAddr, sync::Arc, time::Duration};
use tokio_util::sync::CancellationToken;
use tracing_subscriber::{EnvFilter, fmt};

#[derive(Parser)]
#[command(name = "pranata", version, about = "Pranata API")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Serve the API. Run `migrate` first: the server does not migrate.
    Serve,
    /// Apply migrations with the owner role and exit.
    Migrate,
    /// Exit 0 when the API on this host answers its health endpoint, 1 otherwise.
    Healthcheck,
    /// Print the `OpenAPI` document as JSON.
    Openapi,
    /// Read a spreadsheet from stdin for the import, away from the server's
    /// memory. The server starts it; it needs no configuration.
    #[command(hide = true)]
    ReadSheet,
    /// Manage Users.
    User {
        #[command(subcommand)]
        command: UserCommand,
    },
    /// Manage the Installation's Village.
    Village {
        #[command(subcommand)]
        command: VillageCommand,
    },
}

#[derive(Subcommand)]
enum UserCommand {
    /// Create a User and print the Access Link (valid 24 hours) that lets them
    /// set a password. In R0 every User has full access.
    CreateAdmin {
        /// Sign-in name: 3 to 64 of a-z, 0-9, dot, underscore, hyphen.
        username: String,
        /// Name shown in the interface.
        #[arg(long = "name")]
        name: String,
    },
}

#[derive(Subcommand)]
enum VillageCommand {
    /// Create the Village from its code (fails when one already exists).
    Init {
        /// Village code, dotted (14.05.03.2002) or plain (1405032002).
        #[arg(long)]
        code: String,
    },
}

fn main() -> Result<()> {
    match Cli::parse().command {
        // Before any thread starts: each takes part of the memory it limits.
        Command::ReadSheet => pranata::population::import::read_sheet(),
        command => run(command),
    }
}

#[tokio::main]
async fn run(command: Command) -> Result<()> {
    match command {
        Command::ReadSheet => anyhow::bail!("read-sheet runs without the server"),
        Command::Openapi => {
            println!("{}", openapi::document().to_pretty_json()?);
            Ok(())
        }
        Command::Healthcheck => {
            pranata::healthcheck::run(std::env::var("PRANATA_LISTEN").ok().as_deref()).await
        }
        Command::Migrate => {
            init_tracing();
            let config = MigrationConfig::from_env().context("loading configuration")?;
            db::migrate(&config.migration_database_url).await
        }
        Command::User {
            command: UserCommand::CreateAdmin { username, name },
        } => create_admin(&username, &name).await,
        Command::Village {
            command: VillageCommand::Init { code },
        } => village_init(&code).await,
        Command::Serve => {
            init_tracing();
            serve().await
        }
    }
}

async fn village_init(code: &str) -> Result<()> {
    let code = VillageCode::parse(code).context("invalid village code")?;
    let config = MigrationConfig::from_env().context("loading configuration")?;
    // An operator command, run with the owner role like migrations; the Setup
    // Wizard does the same through the app role (migration 0013).
    let pool = db::connect(&config.migration_database_url).await?;
    match village::init(&pool, &code, &SetupChoices::default(), None).await {
        Ok(profile) => {
            println!(
                "Village initialised: {} ({}, {}, {})",
                profile.name, profile.district, profile.regency, profile.province
            );
            Ok(())
        }
        Err(InitError::UnknownCode) => anyhow::bail!("village code {code} is not in the dataset"),
        Err(InitError::AlreadyInitialised) => anyhow::bail!("a village is already initialised"),
        Err(InitError::Internal(error)) => Err(error),
    }
}

async fn create_admin(username: &str, name: &str) -> Result<()> {
    let config = MigrationConfig::from_env().context("loading configuration")?;
    let public_origin = config::public_origin_from_env().context("loading configuration")?;
    // An operator command, run with the owner role like `village init`, so the
    // running server's environment is not needed to create a User.
    let pool = db::connect(&config.migration_database_url).await?;
    let role = access::administrator_role(&pool).await?;
    let created =
        auth::create_user_with_access_link(&pool, username, name, role, None, SystemClock.now())
            .await
            .map_err(|error| match error {
                pranata::ApiError::Internal(error) => error,
                other => anyhow::anyhow!("{other}"),
            })?;
    println!(
        "{}",
        auth::access_link::url(&public_origin, &created.access_link_token)
    );
    Ok(())
}

fn init_tracing() {
    fmt()
        .json()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();
}

async fn serve() -> Result<()> {
    let config = Config::from_env().context("loading configuration")?;
    let pool = db::connect(&config.database_url).await?;
    let listener = tokio::net::TcpListener::bind(config.listen)
        .await
        .context("binding listener")?;
    tracing::info!(addr = %config.listen, "listening");
    report_population_mismatch(&pool, config.resident_data).await;
    let media_dir = config.media_dir.clone();
    let purger =
        pranata::cache_purge::Purger::new(&config).context("preparing the cache purger")?;
    let webauthn =
        auth::passkey::relying_party(&config.public_origin).context("preparing passkey sign-in")?;
    let state = AppState {
        db: pool,
        config: Arc::new(config),
        clock: Arc::new(SystemClock),
        hasher: HashLimiter::for_host().context("preparing the password hasher")?,
        storage: Arc::new(LocalStorage::new(media_dir)),
        purger,
        webauthn: Arc::new(webauthn),
        printer: pranata::print::Printer::new().context("preparing the print engine")?,
        sheets: SheetReader::new(std::env::current_exe().context("finding this program")?),
    };
    // Exactly one worker; it stops with the server and finishes its current job.
    let shutdown = CancellationToken::new();
    let worker = tokio::spawn(jobs::run_worker(state.clone(), shutdown.clone()));
    let limiter = client_ip::auth_limiter();
    let pruner = tokio::spawn(prune_limiter(limiter.clone(), shutdown.clone()));
    // Connect info gives the limiter the peer address when no proxy header is set.
    let served = axum::serve(
        listener,
        pranata::app_with_limiter(state, &limiter)
            .into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown({
        let shutdown = shutdown.clone();
        async move {
            shutdown_signal().await;
            shutdown.cancel();
        }
    })
    .await
    .context("serving");
    shutdown.cancel();
    worker.await.context("waiting for the job worker")?;
    pruner.await.context("waiting for the limiter pruner")?;
    served
}

/// Say at start what every population request is about to answer with, so the
/// operator does not learn it from a User. The website runs either way.
async fn report_population_mismatch(pool: &sqlx::PgPool, switch: ResidentData) {
    let Some(mode) = Mode::of(switch) else {
        return;
    };
    match state::holds_other(pool, mode).await {
        Ok(false) => {}
        Ok(true) => tracing::error!(
            mode = mode.as_str(),
            "PRANATA_RESIDENT_DATA does not match the data in the database; \
             population data stays refused"
        ),
        Err(error) => tracing::error!(?error, "could not read the population state"),
    }
}

/// Drop rate-limit entries that have refilled completely, so the map of
/// client addresses does not grow without bound.
async fn prune_limiter(limiter: client_ip::AuthLimiter, shutdown: CancellationToken) {
    let mut tick = tokio::time::interval(Duration::from_secs(60));
    loop {
        tokio::select! {
            () = shutdown.cancelled() => return,
            _ = tick.tick() => limiter.limiter().retain_recent(),
        }
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut signal) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            signal.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
}
