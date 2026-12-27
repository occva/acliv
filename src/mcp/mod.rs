pub(crate) mod auth;
mod tools;
mod types;

use rmcp::{transport::stdio, ServiceExt};

#[derive(Clone)]
struct Acliv;

#[tokio::main(flavor = "current_thread")]
pub(super) async fn run() -> Result<(), Box<dyn std::error::Error>> {
    auth::authorize()?;
    Acliv.serve(stdio()).await?.waiting().await?;
    Ok(())
}
