//! Database access. Plain runtime-checked queries so builds do not need a live database.

pub mod contacts;
pub mod credits;
pub mod inbox;

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{postgres::PgPoolOptions, PgPool, Row};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum DbError {
    #[error("not found")]
    NotFound,
    #[error("already exists")]
    Conflict,
    #[error(transparent)]
    Sql(sqlx::Error),
}

impl From<sqlx::Error> for DbError {
    fn from(e: sqlx::Error) -> Self {
        match &e {
            sqlx::Error::RowNotFound => DbError::NotFound,
            sqlx::Error::Database(d) if d.is_unique_violation() => DbError::Conflict,
            _ => DbError::Sql(e),
        }
    }
}

pub type DbResult<T> = Result<T, DbError>;

#[derive(Clone)]
pub struct Db {
    pub pool: PgPool,
}

#[derive(Debug, Serialize)]
pub struct Membership {
    #[serde(rename = "id")]
    pub org_id: Uuid,
    pub name: String,
    pub role: String,
}

#[derive(Debug, Serialize)]
pub struct Member {
    pub user_id: Uuid,
    pub email: Option<String>,
    pub role: String,
    pub status: String,
}

pub struct InviteAccepted {
    pub org_id: Uuid,
    pub role: String,
}

impl Db {
    pub async fn connect(url: &str) -> DbResult<Db> {
        let pool = PgPoolOptions::new()
            .max_connections(10)
            .connect(url)
            .await?;
        Ok(Db { pool })
    }

    pub fn from_pool(pool: PgPool) -> Db {
        Db { pool }
    }

    /// Create an org and make the creator its owner, in one transaction.
    pub async fn create_org(
        &self,
        user: Uuid,
        name: &str,
        industry: Option<&str>,
    ) -> DbResult<Uuid> {
        let mut tx = self.pool.begin().await?;
        let id = jinz_core::new_id();
        sqlx::query("insert into orgs (id, name, industry, created_by) values ($1, $2, $3, $4)")
            .bind(id)
            .bind(name)
            .bind(industry)
            .bind(user)
            .execute(&mut *tx)
            .await?;
        sqlx::query("insert into org_members (org_id, user_id, role) values ($1, $2, 'owner')")
            .bind(id)
            .bind(user)
            .execute(&mut *tx)
            .await?;
        audit(
            &mut tx,
            id,
            Some(user),
            "org.created",
            Some("org"),
            Some(&id.to_string()),
        )
        .await?;
        tx.commit().await?;
        Ok(id)
    }

    pub async fn memberships(&self, user: Uuid) -> DbResult<Vec<Membership>> {
        let rows = sqlx::query(
            "select o.id, o.name, m.role::text as role from org_members m
             join orgs o on o.id = m.org_id
             where m.user_id = $1 and m.status = 'active' order by o.created_at",
        )
        .bind(user)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|r| Membership {
                org_id: r.get("id"),
                name: r.get("name"),
                role: r.get("role"),
            })
            .collect())
    }

    /// The user's role in an org, if they are an active member.
    pub async fn role_of(&self, org: Uuid, user: Uuid) -> DbResult<Option<String>> {
        let r = sqlx::query_scalar::<_, String>(
            "select role::text from org_members where org_id = $1 and user_id = $2 and status = 'active'",
        )
        .bind(org)
        .bind(user)
        .fetch_optional(&self.pool)
        .await?;
        Ok(r)
    }

    pub async fn list_members(&self, org: Uuid) -> DbResult<Vec<Member>> {
        let rows = sqlx::query(
            "select m.user_id, u.email, m.role::text as role, m.status from org_members m
             left join auth.users u on u.id = m.user_id
             where m.org_id = $1 order by m.created_at",
        )
        .bind(org)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|r| Member {
                user_id: r.get("user_id"),
                email: r.get("email"),
                role: r.get("role"),
                status: r.get("status"),
            })
            .collect())
    }

    pub async fn create_invite(
        &self,
        org: Uuid,
        email: &str,
        role: &str,
        token_hash: &[u8],
        expires_at: DateTime<Utc>,
        by: Uuid,
    ) -> DbResult<Uuid> {
        let mut tx = self.pool.begin().await?;
        let id = jinz_core::new_id();
        sqlx::query(
            "insert into invites (id, org_id, email, role, token_hash, expires_at, created_by)
             values ($1, $2, lower($3), $4::org_role, $5, $6, $7)",
        )
        .bind(id)
        .bind(org)
        .bind(email)
        .bind(role)
        .bind(token_hash)
        .bind(expires_at)
        .bind(by)
        .execute(&mut *tx)
        .await?;
        audit(
            &mut tx,
            org,
            Some(by),
            "invite.created",
            Some("invite"),
            Some(&id.to_string()),
        )
        .await?;
        tx.commit().await?;
        Ok(id)
    }

    /// Accept an invite. The signed-in user's email must match the invited email.
    pub async fn accept_invite(
        &self,
        token_hash: &[u8],
        user: Uuid,
        user_email: &str,
    ) -> DbResult<InviteAccepted> {
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query(
            "select id, org_id, role::text as role, email from invites
             where token_hash = $1 and accepted_at is null and expires_at > now() for update",
        )
        .bind(token_hash)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(DbError::NotFound)?;
        let invited: String = row.get("email");
        if !invited.eq_ignore_ascii_case(user_email) {
            return Err(DbError::NotFound);
        }
        let org: Uuid = row.get("org_id");
        let role: String = row.get("role");
        let invite_id: Uuid = row.get("id");
        sqlx::query(
            "insert into org_members (org_id, user_id, role) values ($1, $2, $3::org_role)
             on conflict (org_id, user_id) do update set role = excluded.role, status = 'active'",
        )
        .bind(org)
        .bind(user)
        .bind(&role)
        .execute(&mut *tx)
        .await?;
        sqlx::query("update invites set accepted_at = now() where id = $1")
            .bind(invite_id)
            .execute(&mut *tx)
            .await?;
        audit(
            &mut tx,
            org,
            Some(user),
            "invite.accepted",
            Some("invite"),
            Some(&invite_id.to_string()),
        )
        .await?;
        tx.commit().await?;
        Ok(InviteAccepted { org_id: org, role })
    }

    pub async fn change_role(&self, org: Uuid, target: Uuid, role: &str, by: Uuid) -> DbResult<()> {
        let mut tx = self.pool.begin().await?;
        let n = sqlx::query(
            "update org_members set role = $3::org_role where org_id = $1 and user_id = $2",
        )
        .bind(org)
        .bind(target)
        .bind(role)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if n == 0 {
            return Err(DbError::NotFound);
        }
        audit(
            &mut tx,
            org,
            Some(by),
            "member.role_changed",
            Some("user"),
            Some(&target.to_string()),
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn owner_count(&self, org: Uuid) -> DbResult<i64> {
        Ok(sqlx::query_scalar(
            "select count(*) from org_members where org_id = $1 and role = 'owner' and status = 'active'",
        )
        .bind(org)
        .fetch_one(&self.pool)
        .await?)
    }
}

async fn audit(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    org: Uuid,
    actor: Option<Uuid>,
    action: &str,
    target_type: Option<&str>,
    target_id: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query("insert into audit_log (org_id, actor_id, action, target_type, target_id) values ($1, $2, $3, $4, $5)")
        .bind(org)
        .bind(actor)
        .bind(action)
        .bind(target_type)
        .bind(target_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
