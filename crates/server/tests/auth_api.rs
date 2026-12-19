//! Login, lockout, token rotation, reuse detection, revocation and roles.
#![allow(clippy::unwrap_used)]

mod common;

use axum::http::{Method, StatusCode};
use common::*;
use retailos_server::auth::TokenResponse;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

#[sqlx::test(migrations = "./migrations")]
async fn login_then_me(db: PgPool) {
    let s = shop(&db, "shop-a").await;
    let (app, _) = router(db);
    let device = Uuid::now_v7();
    let tokens = login(&app, "SHOP-A", OWNER_PHONE, device).await; // code is case-insensitive
    assert_eq!(tokens.user.id, s.owner);
    assert_eq!(tokens.device.bill_prefix, "D01");
    assert_eq!(tokens.expires_in, 15 * 60);

    let (status, me) = call(
        &app,
        Method::GET,
        "/v1/me",
        Some(&tokens.access_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["user_id"], json!(s.owner));
    assert_eq!(me["tenant_id"], json!(s.tenant));
    assert_eq!(me["role"], "owner");
    assert_eq!(me["device_id"], json!(device));
}

#[sqlx::test(migrations = "./migrations")]
async fn all_credential_failures_look_the_same(db: PgPool) {
    shop(&db, "shop-a").await;
    let (app, _) = router(db);
    for (code, phone, password) in [
        ("shop-a", OWNER_PHONE, "wrong password!"),
        ("shop-a", "03009999999", PASSWORD),
        ("no-such-shop", OWNER_PHONE, PASSWORD),
    ] {
        let (status, body) = try_login(&app, code, phone, password, Uuid::now_v7()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"], "invalid_credentials");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn five_failures_lock_the_account(db: PgPool) {
    let s = shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    for _ in 0..5 {
        let (status, _) = try_login(
            &app,
            "shop-a",
            OWNER_PHONE,
            "wrong password!",
            Uuid::now_v7(),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    // Correct password is refused while locked, with the same error.
    let (status, body) = try_login(&app, "shop-a", OWNER_PHONE, PASSWORD, Uuid::now_v7()).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"], "invalid_credentials");

    let failures: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE action = 'login_failed' AND actor_id = $1",
    )
    .bind(s.owner)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(failures, 5);

    // After the lock expires, login works again.
    sqlx::query("UPDATE users SET locked_until = now() - interval '1 second' WHERE id = $1")
        .bind(s.owner)
        .execute(&db)
        .await
        .unwrap();
    login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7()).await;
}

async fn refresh(app: &axum::Router, token: &str) -> (StatusCode, serde_json::Value) {
    call(
        app,
        Method::POST,
        "/v1/auth/refresh",
        None,
        Some(json!({ "refresh_token": token })),
    )
    .await
}

#[sqlx::test(migrations = "./migrations")]
async fn refresh_rotates_tokens(db: PgPool) {
    shop(&db, "shop-a").await;
    let (app, _) = router(db);
    let first = login(&app, "shop-a", CASHIER_PHONE, Uuid::now_v7()).await;
    let (status, body) = refresh(&app, &first.refresh_token).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let second: TokenResponse = serde_json::from_value(body).unwrap();
    assert_ne!(second.access_token, first.access_token);
    assert_ne!(second.refresh_token, first.refresh_token);

    let (old, _) = call(&app, Method::GET, "/v1/me", Some(&first.access_token), None).await;
    assert_eq!(old, StatusCode::UNAUTHORIZED);
    let (new, _) = call(
        &app,
        Method::GET,
        "/v1/me",
        Some(&second.access_token),
        None,
    )
    .await;
    assert_eq!(new, StatusCode::OK);
}

#[sqlx::test(migrations = "./migrations")]
async fn reused_refresh_token_revokes_the_whole_login(db: PgPool) {
    shop(&db, "shop-a").await;
    let (app, _) = router(db);
    let first = login(&app, "shop-a", AGENT_PHONE, Uuid::now_v7()).await;
    let (_, body) = refresh(&app, &first.refresh_token).await;
    let second: TokenResponse = serde_json::from_value(body).unwrap();

    // Attacker replays the old refresh token.
    let (status, _) = refresh(&app, &first.refresh_token).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // The legitimate client's current tokens are now dead too.
    let (status, _) = refresh(&app, &second.refresh_token).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = call(
        &app,
        Method::GET,
        "/v1/me",
        Some(&second.access_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrations = "./migrations")]
async fn logout_ends_the_session(db: PgPool) {
    shop(&db, "shop-a").await;
    let (app, _) = router(db);
    let t = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7()).await;
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/auth/logout",
        Some(&t.access_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(&app, Method::GET, "/v1/me", Some(&t.access_token), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = refresh(&app, &t.refresh_token).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrations = "./migrations")]
async fn revoked_device_and_inactive_user_are_locked_out(db: PgPool) {
    let s = shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    let device = Uuid::now_v7();
    let t = login(&app, "shop-a", AGENT_PHONE, device).await;

    sqlx::query("UPDATE devices SET revoked_at = now() WHERE id = $1")
        .bind(device)
        .execute(&db)
        .await
        .unwrap();
    let (status, _) = call(&app, Method::GET, "/v1/me", Some(&t.access_token), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, body) = try_login(&app, "shop-a", AGENT_PHONE, PASSWORD, device).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"], "device_revoked");

    let t2 = login(&app, "shop-a", AGENT_PHONE, Uuid::now_v7()).await;
    sqlx::query("UPDATE users SET active = false WHERE id = $1")
        .bind(s.agent)
        .execute(&db)
        .await
        .unwrap();
    let (status, _) = call(&app, Method::GET, "/v1/me", Some(&t2.access_token), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = try_login(&app, "shop-a", AGENT_PHONE, PASSWORD, Uuid::now_v7()).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrations = "./migrations")]
async fn devices_get_distinct_bill_prefixes_and_keep_them(db: PgPool) {
    shop(&db, "shop-a").await;
    let (app, _) = router(db);
    let (d1, d2) = (Uuid::now_v7(), Uuid::now_v7());
    assert_eq!(
        login(&app, "shop-a", OWNER_PHONE, d1)
            .await
            .device
            .bill_prefix,
        "D01"
    );
    assert_eq!(
        login(&app, "shop-a", CASHIER_PHONE, d2)
            .await
            .device
            .bill_prefix,
        "D02"
    );
    assert_eq!(
        login(&app, "shop-a", CASHIER_PHONE, d1)
            .await
            .device
            .bill_prefix,
        "D01"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn device_id_of_another_shop_is_refused(db: PgPool) {
    shop(&db, "shop-a").await;
    shop(&db, "shop-b").await;
    let (app, _) = router(db);
    let device = Uuid::now_v7();
    login(&app, "shop-a", OWNER_PHONE, device).await;
    let (status, body) = try_login(&app, "shop-b", OWNER_PHONE, PASSWORD, device).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
}

#[sqlx::test(migrations = "./migrations")]
async fn secrets_are_stored_only_as_hashes(db: PgPool) {
    shop(&db, "shop-a").await;
    let (app, _) = router(db.clone());
    let t = login(&app, "shop-a", OWNER_PHONE, Uuid::now_v7()).await;
    let hash: String =
        sqlx::query_scalar("SELECT password_hash FROM users WHERE phone = $1 LIMIT 1")
            .bind(OWNER_PHONE)
            .fetch_one(&db)
            .await
            .unwrap();
    assert!(hash.starts_with("$argon2id$"), "{hash}");
    let raw_token_stored: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM sessions
                         WHERE position(convert_to($1, 'UTF8') IN access_hash) > 0
                            OR position(convert_to($1, 'UTF8') IN refresh_hash) > 0)",
    )
    .bind(&t.access_token)
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(!raw_token_stored);
}

#[sqlx::test(migrations = "./migrations")]
async fn requests_without_valid_token_are_rejected(db: PgPool) {
    shop(&db, "shop-a").await;
    let (app, _) = router(db);
    for token in [None, Some("garbage"), Some("")] {
        let (status, body) = call(&app, Method::GET, "/v1/me", token, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"], "unauthorized");
    }
    let (status, _) = call(&app, Method::GET, "/v1/sync/pull", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}
