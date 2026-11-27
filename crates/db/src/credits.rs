//! Prepaid credits in paise. The ledger is append-only; every write locks the org row so two
//! calls cannot both spend the same money.

use crate::{Db, DbError, DbResult};
use serde::Serialize;
use sqlx::{Postgres, Row, Transaction};
use uuid::Uuid;

#[derive(Debug, Serialize)]
pub struct Balance {
    pub balance_paise: i64,
    pub held_paise: i64,
    pub available_paise: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum HoldResult {
    Placed,
    AlreadyHeld,
    Insufficient { available_paise: i64 },
}

async fn lock_and_balance(tx: &mut Transaction<'_, Postgres>, org: Uuid) -> DbResult<i64> {
    let ok = sqlx::query("select 1 from orgs where id = $1 for update")
        .bind(org)
        .fetch_optional(&mut **tx)
        .await?;
    if ok.is_none() {
        return Err(DbError::NotFound);
    }
    let b: Option<i64> = sqlx::query_scalar(
        "select balance_after_paise from credit_ledger where org_id = $1 order by id desc limit 1",
    )
    .bind(org)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(b.unwrap_or(0))
}

async fn held(tx: &mut Transaction<'_, Postgres>, org: Uuid) -> DbResult<i64> {
    Ok(sqlx::query_scalar(
        "select coalesce(sum(amount_paise), 0)::bigint from credit_holds where org_id = $1 and status = 'open'",
    )
    .bind(org)
    .fetch_one(&mut **tx)
    .await?)
}

async fn append(
    tx: &mut Transaction<'_, Postgres>,
    org: Uuid,
    kind: &str,
    amount: i64,
    balance_after: i64,
    ref_type: &str,
    ref_id: &str,
) -> DbResult<()> {
    sqlx::query("insert into credit_ledger (org_id, entry_type, amount_paise, balance_after_paise, ref_type, ref_id) values ($1,$2,$3,$4,$5,$6)")
        .bind(org).bind(kind).bind(amount).bind(balance_after).bind(ref_type).bind(ref_id)
        .execute(&mut **tx).await?;
    Ok(())
}

impl Db {
    pub async fn balance(&self, org: Uuid) -> DbResult<Balance> {
        let mut tx = self.pool.begin().await?;
        let bal = lock_and_balance(&mut tx, org).await?;
        let h = held(&mut tx, org).await?;
        Ok(Balance {
            balance_paise: bal,
            held_paise: h,
            available_paise: bal - h,
        })
    }

    /// Add credits. Safe to call twice with the same `payment_ref` (e.g. a repeated webhook).
    /// Returns false when it was already applied.
    pub async fn topup(&self, org: Uuid, paise: i64, payment_ref: &str) -> DbResult<bool> {
        if paise <= 0 {
            return Err(DbError::NotFound);
        }
        let mut tx = self.pool.begin().await?;
        let bal = lock_and_balance(&mut tx, org).await?;
        let seen: Option<i64> = sqlx::query_scalar(
            "select id from credit_ledger where org_id = $1 and entry_type = 'topup' and ref_id = $2",
        )
        .bind(org)
        .bind(payment_ref)
        .fetch_optional(&mut *tx)
        .await?;
        if seen.is_some() {
            return Ok(false);
        }
        append(
            &mut tx,
            org,
            "topup",
            paise,
            bal + paise,
            "payment",
            payment_ref,
        )
        .await?;
        tx.commit().await?;
        Ok(true)
    }

    /// Reserve credits for a campaign or call. Fails cleanly when the balance is too low.
    pub async fn place_hold(
        &self,
        org: Uuid,
        ref_type: &str,
        ref_id: &str,
        paise: i64,
    ) -> DbResult<HoldResult> {
        let mut tx = self.pool.begin().await?;
        let bal = lock_and_balance(&mut tx, org).await?;
        let exists = sqlx::query("select 1 from credit_holds where ref_type = $1 and ref_id = $2")
            .bind(ref_type)
            .bind(ref_id)
            .fetch_optional(&mut *tx)
            .await?;
        if exists.is_some() {
            return Ok(HoldResult::AlreadyHeld);
        }
        let available = bal - held(&mut tx, org).await?;
        if available < paise {
            return Ok(HoldResult::Insufficient {
                available_paise: available,
            });
        }
        sqlx::query("insert into credit_holds (org_id, ref_type, ref_id, amount_paise) values ($1,$2,$3,$4)")
            .bind(org).bind(ref_type).bind(ref_id).bind(paise)
            .execute(&mut *tx).await?;
        append(&mut tx, org, "hold", 0, bal, ref_type, ref_id).await?;
        tx.commit().await?;
        Ok(HoldResult::Placed)
    }

    /// Charge the real cost and free the hold. Cost may be lower or higher than the hold;
    /// the balance may go slightly negative only if usage exceeded the hold.
    /// Returns the amount charged. Settling twice is a no-op.
    pub async fn settle_hold(
        &self,
        org: Uuid,
        ref_type: &str,
        ref_id: &str,
        actual_paise: i64,
    ) -> DbResult<Option<i64>> {
        let mut tx = self.pool.begin().await?;
        let bal = lock_and_balance(&mut tx, org).await?;
        let row = sqlx::query("select id from credit_holds where org_id = $1 and ref_type = $2 and ref_id = $3 and status = 'open'")
            .bind(org).bind(ref_type).bind(ref_id)
            .fetch_optional(&mut *tx).await?;
        let Some(row) = row else { return Ok(None) };
        let hold_id: Uuid = row.get("id");
        sqlx::query("update credit_holds set status = 'settled' where id = $1")
            .bind(hold_id)
            .execute(&mut *tx)
            .await?;
        let charge = actual_paise.max(0);
        append(
            &mut tx,
            org,
            "usage",
            -charge,
            bal - charge,
            ref_type,
            ref_id,
        )
        .await?;
        tx.commit().await?;
        Ok(Some(charge))
    }

    pub async fn release_hold(&self, org: Uuid, ref_type: &str, ref_id: &str) -> DbResult<bool> {
        let mut tx = self.pool.begin().await?;
        let bal = lock_and_balance(&mut tx, org).await?;
        let n = sqlx::query("update credit_holds set status = 'released' where org_id = $1 and ref_type = $2 and ref_id = $3 and status = 'open'")
            .bind(org).bind(ref_type).bind(ref_id)
            .execute(&mut *tx).await?.rows_affected();
        if n == 0 {
            return Ok(false);
        }
        append(&mut tx, org, "release", 0, bal, ref_type, ref_id).await?;
        tx.commit().await?;
        Ok(true)
    }
}

impl Db {
    /// Manual balance change by a platform admin (until online payments exist).
    /// Positive adds credits, negative removes them but never below zero.
    /// Returns the new balance. Always leaves an audit entry with the reason.
    pub async fn admin_adjust(&self, org: Uuid, paise: i64, note: &str) -> DbResult<i64> {
        let mut tx = self.pool.begin().await?;
        let bal = lock_and_balance(&mut tx, org).await?;
        let new = bal + paise;
        if paise == 0 || new < 0 {
            return Err(DbError::Conflict);
        }
        let kind = if paise > 0 { "topup" } else { "adjustment" };
        sqlx::query("insert into credit_ledger (org_id, entry_type, amount_paise, balance_after_paise, ref_type, ref_id, meta) values ($1,$2,$3,$4,'admin',$5,$6)")
            .bind(org).bind(kind).bind(paise).bind(new).bind(Uuid::now_v7().to_string()).bind(serde_json::json!({ "note": note }))
            .execute(&mut *tx).await?;
        sqlx::query("insert into audit_log (org_id, action, target_type, meta) values ($1,'admin.credit','org',$2)")
            .bind(org).bind(serde_json::json!({ "paise": paise, "note": note })).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(new)
    }
}

impl Db {
    /// Charge real usage when there is no open hold (for example a retry after a campaign finished).
    /// Charges at most what the balance holds. Returns what was charged.
    pub async fn debit(
        &self,
        org: Uuid,
        paise: i64,
        ref_type: &str,
        ref_id: &str,
    ) -> DbResult<i64> {
        let mut tx = self.pool.begin().await?;
        let bal = lock_and_balance(&mut tx, org).await?;
        let charge = paise.min(bal).max(0);
        if charge > 0 {
            append(
                &mut tx,
                org,
                "usage",
                -charge,
                bal - charge,
                ref_type,
                ref_id,
            )
            .await?;
        }
        tx.commit().await?;
        Ok(charge)
    }
}
