mod api;
mod authentication;
mod cli;
mod commands;
mod mcp;
mod pb_signature;
mod signature;

extern crate prettytable;

use std::env;

use clap::Parser;
use simple_logger::{init_with_env, SimpleLogger};

use crate::authentication::{Authentication, AuthenticationError};

fn main() {
    if env::var("RUST_LOG").is_ok() {
        init_with_env().unwrap();
    } else {
        let log_level = {
            if cfg!(debug_assertions) {
                log::LevelFilter::Debug
            } else {
                log::LevelFilter::Info
            }
        };
        SimpleLogger::new().with_level(log_level).init().unwrap();
    }

    let _sentry_dsn = "https://456e5b778e1f09aaaff0fd3e2da556a5@sentry.srly.io/17";

    let _guard = sentry::init((
        _sentry_dsn,
        // ClientOptions is #[non_exhaustive] since sentry 0.49.
        sentry::ClientOptions::new().maybe_release(sentry::release_name!()),
    ));

    let cli = cli::Cli::parse();
    cli::handle_cli(&cli);
}
