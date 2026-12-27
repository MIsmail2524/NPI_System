//! Client ↔ real server (in-process, real Postgres): offline work, sync,
//! agents, rejections. Proves local balances equal the server ledger.
#![allow(clippy::unwrap_used)]

use std::net::SocketAddr;

use retailos_client::{BillInput, Client, ClientError, CustomerInput, InstallmentInput};
use retailos_core::ledger::Account;
use retailos_core::schedule::Frequency;
use retailos_core::sync::{BillLine, MarkupData};
use retailos_server::auth::hash_password;
use retailos_server::ledger::balance;
use retailos_server::{AppState, app};
use sqlx::PgPool;
use time::{Date, Month};
use uuid::Uuid;

const PASSWORD: &str = "correct horse battery";

struct Shop {
    tenant: Uuid,
    agent: Uuid,
    url: String,
}

async fn start(db: &PgPool) -> Shop {
    let tenant = Uuid::now_v7();
    let agent = Uuid::now_v7();
    sqlx::query("INSERT INTO tenants (id, name, code) VALUES ($1, 'Shop', 'shop-a')")
        .bind(tenant)
        .execute(db)
        .await
        .unwrap();
    let hash = hash_password(PASSWORD).unwrap();
    for (id, phone, role) in [
        (Uuid::now_v7(), "03000000001", "owner"),
        (Uuid::now_v7(), "03000000002", "cashier"),
        (agent, "03000000003", "agent"),
    ] {
        sqlx::query(
            "INSERT INTO users (id, tenant_id, name, phone, role, password_hash) VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(tenant)
        .bind(role)
        .bind(phone)
        .bind(role)
        .bind(&hash)
        .execute(db)
        .await
        .unwrap();
    }
    let listener = tokio::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let router = app(AppState::new(db.clone()));
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    Shop {
        tenant,
        agent,
        url: format!("http://{addr}"),
    }
}

async fn client(shop: &Shop, phone: &str) -> Client {
    let c = Client::open(None, &shop.url).unwrap();
    c.login("shop-a", phone, PASSWORD, "Test PC").await.unwrap();
    c
}

async fn server_receivable(db: &PgPool, tenant: Uuid, customer: Uuid) -> i64 {
    let mut tx = retailos_server::db::begin_tenant(db, tenant).await.unwrap();
    balance(&mut tx, tenant, Account::CustomerReceivable(customer))
        .await
        .unwrap()
}

fn line(qty: i64, price: i64) -> BillLine {
    BillLine {
        product_id: None,
        description: "Door hinge".into(),
        quantity: qty,
        unit: "dz".into(),
        unit_factor: 12,
        unit_price: price,
    }
}

#[sqlx::test(migrations = "../server/migrations")]
async fn offline_work_syncs_once_and_matches_server(db: PgPool) {
    let shop = start(&db).await;
    let counter = client(&shop, "03000000002").await;
    let owner = client(&shop, "03000000001").await;

    // All of this happens without touching the network.
    let ali = counter
        .save_customer(CustomerInput {
            name: "Ali Raza".into(),
            phone: Some("03211234567".into()),
            area: Some("Saddar".into()),
            ..Default::default()
        })
        .unwrap();
    let (_, number) = counter
        .create_bill(BillInput {
            customer_id: Some(ali),
            lines: vec![line(2, 15_000), line(1, 2_500)],
            discount: 500,
            paid_now: 10_000,
            ..BillInput::default()
        })
        .unwrap();
    assert!(number.ends_with("-000001"), "{number}");
    counter.record_payment(ali, 4_000).unwrap();
    let plan = counter
        .create_installment_sale(InstallmentInput {
            customer_id: ali,
            cash_price: 5_000_000,
            markup: MarkupData::Percent(2_000),
            advance: 1_000_000,
            installments: 10,
            frequency: Frequency::Monthly,
            first_due: Date::from_calendar_date(2027, Month::January, 31).unwrap(),
        })
        .unwrap();
    counter.record_installment_payment(plan, 500_000).unwrap();

    // 32,500 - 500 - 10,000 - 4,000 + 5,000,000 - 500,000
    let expected = 4_518_000;
    assert_eq!(counter.customer(ali).unwrap().unwrap().balance, expected);
    assert_eq!(counter.status().unwrap().pending, 5);
    assert!(counter.statement(ali).unwrap().iter().all(|l| !l.synced));

    // Sync twice: the second run must change nothing.
    let first = counter.sync().await.unwrap();
    assert_eq!(first.pushed, 5);
    assert_eq!(first.rejected, 0);
    let second = counter.sync().await.unwrap();
    assert_eq!(second.pushed, 0);
    assert_eq!(counter.customer(ali).unwrap().unwrap().balance, expected);
    assert!(counter.statement(ali).unwrap().iter().all(|l| l.synced));

    assert_eq!(server_receivable(&db, shop.tenant, ali).await, expected);
    owner.sync().await.unwrap();
    let seen = owner.customer(ali).unwrap().unwrap();
    assert_eq!(seen.balance, expected);
    assert_eq!(seen.name, "Ali Raza");
    let statement = owner.statement(ali).unwrap();
    assert_eq!(statement.len(), 4);
    assert_eq!(statement.last().unwrap().running_balance, expected);
}

#[sqlx::test(migrations = "../server/migrations")]
async fn rejected_changes_are_undone_locally_and_listed(db: PgPool) {
    let shop = start(&db).await;
    let counter = client(&shop, "03000000002").await;
    let ali = counter
        .save_customer(CustomerInput {
            name: "Ali".into(),
            ..Default::default()
        })
        .unwrap();
    // 5% discount: allowed locally, but above the cashier's 2% limit on the server.
    counter
        .create_bill(BillInput {
            customer_id: Some(ali),
            lines: vec![line(1, 10_000)],
            discount: 500,
            paid_now: 0,
            ..BillInput::default()
        })
        .unwrap();
    assert_eq!(counter.customer(ali).unwrap().unwrap().balance, 9_500);

    let report = counter.sync().await.unwrap();
    assert_eq!(report.rejected, 1);
    assert_eq!(counter.customer(ali).unwrap().unwrap().balance, 0);
    let rejected = counter.rejected().unwrap();
    assert_eq!(rejected.len(), 1);
    assert_eq!(rejected[0].kind, "bill");
    assert!(rejected[0].reason.contains("discount"));
    assert_eq!(counter.status().unwrap().pending, 0);
    assert_eq!(server_receivable(&db, shop.tenant, ali).await, 0);
}

#[sqlx::test(migrations = "../server/migrations")]
async fn agents_only_get_their_customers(db: PgPool) {
    let shop = start(&db).await;
    let owner = client(&shop, "03000000001").await;
    let mine = owner
        .save_customer(CustomerInput {
            name: "Assigned".into(),
            assigned_agent_id: Some(shop.agent),
            ..Default::default()
        })
        .unwrap();
    owner
        .save_customer(CustomerInput {
            name: "Someone else".into(),
            ..Default::default()
        })
        .unwrap();
    owner.record_payment(mine, 100).unwrap();
    owner.sync().await.unwrap();

    let agent = client(&shop, "03000000003").await;
    agent.sync().await.unwrap();
    let visible = agent.search_customers("", 50).unwrap();
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0].id, mine);
    assert_eq!(visible[0].balance, -100);

    agent.record_payment(mine, 900).unwrap();
    agent.sync().await.unwrap();
    assert_eq!(server_receivable(&db, shop.tenant, mine).await, -1_000);
    let mut tx = retailos_server::db::begin_tenant(&db, shop.tenant)
        .await
        .unwrap();
    assert_eq!(
        balance(&mut tx, shop.tenant, Account::AgentCash(shop.agent))
            .await
            .unwrap(),
        900
    );
}

#[sqlx::test(migrations = "../server/migrations")]
async fn sync_while_offline_fails_safely_then_recovers(db: PgPool) {
    let shop = start(&db).await;
    // A client pointed at a dead address can still work offline.
    let offline = Client::open(None, "http://127.0.0.1:1").unwrap();
    let err = offline
        .login("shop-a", "03000000002", PASSWORD, "PC")
        .await
        .unwrap_err();
    assert!(err.is_transient(), "{err}");
    assert!(matches!(
        offline.sync().await,
        Err(ClientError::NotLoggedIn) | Err(ClientError::Network(_))
    ));

    let counter = client(&shop, "03000000002").await;
    let c = counter
        .save_customer(CustomerInput {
            name: "Later".into(),
            ..Default::default()
        })
        .unwrap();
    counter.record_payment(c, 250).unwrap();
    counter.sync().await.unwrap();
    assert_eq!(server_receivable(&db, shop.tenant, c).await, -250);
}

#[test]
fn invalid_input_is_refused_before_queueing() {
    let c = Client::open(None, "http://127.0.0.1:1").unwrap();
    assert!(c.save_customer(CustomerInput::default()).is_err());
    assert!(c.record_payment(Uuid::now_v7(), 100).is_err()); // unknown customer
    let id = c
        .save_customer(CustomerInput {
            name: "X".into(),
            ..Default::default()
        })
        .unwrap();
    assert!(c.record_payment(id, 0).is_err());
    // Bill without login has no number range.
    assert!(
        c.create_bill(BillInput {
            customer_id: Some(id),
            lines: vec![line(1, 100)],
            discount: 0,
            paid_now: 0,
            ..BillInput::default()
        })
        .is_err()
    );
    assert_eq!(c.status().unwrap().pending, 1); // only the customer
}

#[test]
fn urdu_names_are_kept_cleared_and_searched() {
    let c = Client::open(None, "http://127.0.0.1:1").unwrap();
    let id = c
        .save_customer(CustomerInput {
            name: "Hamza Traders".into(),
            name_ur: Some(" حمزہ ٹریڈرز ".into()),
            ..Default::default()
        })
        .unwrap();
    let found = c.search_customers("حمزہ", 10).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name_ur.as_deref(), Some("حمزہ ٹریڈرز"));
    assert_eq!(c.search_customers("hamza", 10).unwrap()[0].id, id);
    // An edit that does not send the Urdu name keeps it.
    c.save_customer(CustomerInput {
        id: Some(id),
        name: "Hamza Traders & Co".into(),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(
        c.customer(id).unwrap().unwrap().name_ur.as_deref(),
        Some("حمزہ ٹریڈرز")
    );
    // An empty Urdu name clears it.
    c.save_customer(CustomerInput {
        id: Some(id),
        name: "Hamza Traders & Co".into(),
        name_ur: Some(String::new()),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(c.customer(id).unwrap().unwrap().name_ur, None);
    assert!(c.search_customers("حمزہ", 10).unwrap().is_empty());
    // Setting only the Urdu name keeps the phone and area.
    c.set_customer_urdu_name(id, "حمزہ").unwrap();
    let again = c.customer(id).unwrap().unwrap();
    assert_eq!(again.name_ur.as_deref(), Some("حمزہ"));
    assert_eq!(again.name, "Hamza Traders & Co");
    assert!(c.set_customer_urdu_name(Uuid::now_v7(), "x").is_err());
    // Too long is refused before it is queued.
    assert!(
        c.save_customer(CustomerInput {
            name: "X".into(),
            name_ur: Some("ح".repeat(201)),
            ..Default::default()
        })
        .is_err()
    );
}

#[sqlx::test(migrations = "../server/migrations")]
async fn shop_operations_sync_and_reports(db: PgPool) {
    let shop = start(&db).await;
    let owner = client(&shop, "03000000001").await;
    let agent = client(&shop, "03000000003").await;
    let ali = owner
        .save_customer(CustomerInput {
            name: "Ali".into(),
            assigned_agent_id: Some(shop.agent),
            ..Default::default()
        })
        .unwrap();
    let (bill_id, _) = owner
        .create_bill(BillInput {
            customer_id: Some(ali),
            lines: vec![line(1, 10_000)],
            discount: 0,
            paid_now: 4_000,
            ..BillInput::default()
        })
        .unwrap();
    owner
        .record_return(Some(ali), 1_000, false, "Wrong size")
        .unwrap();
    owner.record_expense("Tea", 300, None).unwrap();
    owner.sync().await.unwrap();

    agent.sync().await.unwrap();
    agent.record_payment(ali, 2_000).unwrap();
    agent.sync().await.unwrap();

    owner.record_handover(shop.agent, 1_900).unwrap();
    let day = time::OffsetDateTime::now_utc().date();
    owner
        .record_day_close(day, 5_600, Some("Evening".into()))
        .unwrap();
    let report = owner.sync().await.unwrap();
    assert_eq!(report.rejected, 0, "{:?}", owner.rejected().unwrap());

    // 10,000 bill − 4,000 paid − 1,000 return − 2,000 collected
    assert_eq!(owner.customer(ali).unwrap().unwrap().balance, 3_000);
    assert_eq!(server_receivable(&db, shop.tenant, ali).await, 3_000);
    let mut tx = retailos_server::db::begin_tenant(&db, shop.tenant)
        .await
        .unwrap();
    // Drawer: 4,000 − 300 + 1,900 = 5,600; counted exactly.
    assert_eq!(
        balance(&mut tx, shop.tenant, Account::Cash).await.unwrap(),
        5_600
    );
    assert_eq!(
        balance(&mut tx, shop.tenant, Account::CashShortage)
            .await
            .unwrap(),
        100
    );
    drop(tx);

    let dashboard = owner.get_json("/v1/reports/dashboard").await.unwrap();
    assert_eq!(dashboard["receivable"], 3_000);
    assert_eq!(dashboard["agents"][0]["holding"], 0);

    // Receipt numbering: first print original, later prints duplicate.
    assert!(owner.bill(bill_id).unwrap().is_some());
    assert_eq!(owner.count_print(bill_id).unwrap(), 0);
    assert_eq!(owner.count_print(bill_id).unwrap(), 1);
}

#[sqlx::test(migrations = "../server/migrations")]
async fn catalog_barcodes_and_local_stock(db: PgPool) {
    use retailos_client::{PackUnitData, ProductData, PurchaseData, PurchaseLine, SupplierData};

    let shop = start(&db).await;
    let owner = client(&shop, "03000000001").await;
    let counter = client(&shop, "03000000002").await;
    let hinge = owner
        .save_product(ProductData {
            id: Uuid::nil(),
            name: "Door hinge 4 inch".into(),
            code: Some("1001".into()),
            barcodes: vec![" 8961001 ".into()],
            category: Some("Hardware".into()),
            base_unit: "pc".into(),
            retail_price: 1_500,
            wholesale_price: Some(1_300),
            cost_price: Some(900),
            pack_units: vec![PackUnitData {
                name: "dz".into(),
                factor: 12,
                price: Some(16_000),
            }],
            active: true,
            reorder_level: None,
            name_ur: Some("قبضہ".into()),
        })
        .unwrap();
    let supplier = owner
        .save_supplier(SupplierData {
            id: Uuid::nil(),
            name: "Karachi Traders".into(),
            phone: Some("021 3456 7890".into()),
            address: None,
            code: None,
        })
        .unwrap();
    owner
        .record_purchase(PurchaseData {
            purchase_id: Uuid::nil(),
            supplier_id: supplier,
            invoice_no: Some("KT-1".into()),
            lines: vec![PurchaseLine {
                product_id: hinge,
                quantity: 4,
                unit_factor: 12,
                unit_cost: 10_000,
            }],
            paid_cash: 0,
            paid_bank: 0,
        })
        .unwrap();
    assert_eq!(owner.search_products("hinge", 10).unwrap()[0].stock, 48);
    owner.sync().await.unwrap();

    // The counter PC gets the catalog, finds the item by barcode, sells 1 dozen.
    counter.sync().await.unwrap();
    let found = counter.product_by_code("8961001").unwrap().unwrap();
    assert_eq!(found.id, hinge);
    assert_eq!(found.stock, 48);
    assert_eq!(found.pack_units[0].factor, 12);
    assert_eq!(counter.product_by_code("1001").unwrap().unwrap().id, hinge);
    // The Urdu name travels with the catalog and finds the item too.
    assert_eq!(found.name_ur.as_deref(), Some("قبضہ"));
    assert_eq!(counter.search_products("قبضہ", 10).unwrap()[0].id, hinge);
    assert!(counter.product_by_code("nope").unwrap().is_none());
    counter
        .create_bill(BillInput {
            customer_id: None,
            lines: vec![BillLine {
                product_id: Some(hinge),
                description: found.name.clone(),
                quantity: 1,
                unit: "dz".into(),
                unit_factor: 12,
                unit_price: 16_000,
            }],
            discount: 0,
            paid_now: 10_000,
            paid_bank: 6_000,
            walk_in_name: Some("Bilal".into()),
            walk_in_phone: Some("0333 1234567".into()),
        })
        .unwrap();
    assert_eq!(counter.product_by_code("1001").unwrap().unwrap().stock, 36);
    let report = counter.sync().await.unwrap();
    assert_eq!(report.rejected, 0, "{:?}", counter.rejected().unwrap());
    owner.sync().await.unwrap();
    assert_eq!(owner.product_by_code("1001").unwrap().unwrap().stock, 36);
    let server_stock: i64 =
        sqlx::query_scalar("SELECT quantity FROM stock_balances WHERE product_id = $1")
            .bind(hinge)
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(server_stock, 36);
    assert_eq!(
        owner.suppliers().unwrap()[0].phone.as_deref(),
        Some("02134567890")
    );
}
