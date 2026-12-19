//! Database access helpers.

use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

/// Start a transaction scoped to one tenant.
///
/// The transaction switches to the restricted `retailos_app` role, so row-level
/// security applies even when the pool connects as a privileged user, and
/// sets `app.tenant_id`, which every RLS policy reads. Both settings end
/// with the transaction.
pub async fn begin_tenant(
    pool: &PgPool,
    tenant_id: Uuid,
) -> sqlx::Result<Transaction<'static, Postgres>> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET LOCAL ROLE retailos_app")
        .execute(&mut *tx)
        .await?;
    sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
        .bind(tenant_id.to_string())
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}
