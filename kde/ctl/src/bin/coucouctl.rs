//! `coucouctl`: see `coucou_ctl::cli`.

#[tokio::main]
async fn main() {
    std::process::exit(coucou_ctl::cli::run().await);
}
