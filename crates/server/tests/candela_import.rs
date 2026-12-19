//! Candela importer against made-up rows shaped like the real export.
#![allow(clippy::unwrap_used, clippy::type_complexity)]

use std::path::PathBuf;

use retailos_core::ledger::Account;
use retailos_server::admin::create_shop;
use retailos_server::candela::import_candela;
use retailos_server::ledger::{balance, balance_mismatches};
use sqlx::PgPool;
use uuid::Uuid;

fn export_dir(files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("candela-test-{}", Uuid::now_v7()));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, text) in files {
        std::fs::write(dir.join(name), text).unwrap();
    }
    dir
}

// Fictional people and items only.
const MEMBERS: &str = "\u{feff}member_id,shop_id,member_no,member_name,house_address,block_address,street_address,phone_Res,phone_Off,phone_Mobile,nic_no,credit_limit,allow_credit,Cust_Address
101,1,C-0001,\"Raza, Test\",House 1,Block A,Street 9,042-35123456,,0300-1112233,3520212345671,50000.0000,True,
102,1,C-0002,Ayesha Test,,,,,,0301 2223344,12345,0.0000,0,Somewhere 5
103,1,C-0003,Bilal Test,,,,NULL,,,,,1,
";
const SUPPLIERS: &str = "supplier_id,field_name,field_code,phone1,mobile,address,Company_Name
7,Ignored,S07,021-34567890,,Karachi,Test Traders
";
const PRODUCTS: &str = "product_id,line_item_id,item_name,category_id,Average_cost,Product_code,Product_number,supplier_id,status,number_of_pieces
501,1,Test hinge,3,12.3456,1001,,7,1,12
502,2,Test lock,3,450.0000,1002,,7,1,1
503,3,Duplicate code item,3,10.0000,1002,,7,0,1
";
const PRICES: &str = "code,retail_price,wholesale_price\n1001,15.00,13.50\n1002,700,\n";
const BALANCES: &str = "member_no,balance\nC-0001,12500.50\nC-0002,-300\nC-0003,0\n";
const SUPPLIER_BALANCES: &str = "supplier_id,balance\n7,80000\n";
const STOCK: &str = "code,quantity\n1001,120.0000\n1002,7\n";

async fn tenant(db: &PgPool) -> Uuid {
    create_shop(
        db,
        "candela-shop",
        "Test Shop",
        "Owner",
        "03000000001",
        "owner password 1",
    )
    .await
    .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn dry_run_then_commit_then_rerun(db: PgPool) {
    let tenant = tenant(&db).await;
    let dir = export_dir(&[
        ("tblMemberInfo.csv", MEMBERS),
        ("tblDefSuppliers.csv", SUPPLIERS),
        ("tblDefProducts.csv", PRODUCTS),
        ("prices.csv", PRICES),
        ("customer_balances.csv", BALANCES),
        ("supplier_balances.csv", SUPPLIER_BALANCES),
        ("stock.csv", STOCK),
    ]);

    let dry = import_candela(&db, "candela-shop", &dir, false)
        .await
        .unwrap();
    assert!(!dry.committed);
    assert_eq!(dry.customers_owed, 1_250_050);
    assert_eq!(dry.customer_advances, 30_000);
    assert_eq!(dry.suppliers_owed, 8_000_000);
    let warnings = dry.warnings.join("\n");
    assert!(warnings.contains("CNIC 12345"), "{warnings}");
    assert!(warnings.contains("12.3456 rounded"), "{warnings}");
    assert!(warnings.contains("item code 1002 used twice"), "{warnings}");
    assert!(warnings.contains("1 products have no price"), "{warnings}");
    let customers: i64 = sqlx::query_scalar("SELECT count(*) FROM customers")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(customers, 0, "dry run must not write");

    let done = import_candela(&db, "candela-shop", &dir, true)
        .await
        .unwrap();
    assert!(done.committed, "{done:#?}");
    assert!(done.rejected.is_empty());

    let rows: Vec<(
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        i64,
        bool,
        Option<String>,
    )> = sqlx::query_as(
        "SELECT name, code, phone, phone2, cnic, credit_limit, allow_credit, legacy_id
               FROM customers ORDER BY code",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].0, "Raza, Test");
    assert_eq!(rows[0].2.as_deref(), Some("03001112233"));
    assert_eq!(rows[0].3.as_deref(), Some("04235123456"));
    assert_eq!(rows[0].4.as_deref(), Some("35202-1234567-1"));
    assert_eq!(rows[0].5, 5_000_000);
    assert!(rows[0].6);
    assert_eq!(rows[0].7.as_deref(), Some("101"));
    assert!(!rows[1].6, "allow_credit 0 → false");
    assert_eq!(rows[1].4, None);

    let products: Vec<(String, Option<String>, i64, Option<i64>, Option<i64>, bool)> = sqlx::query_as(
        "SELECT name, sku, retail_price, wholesale_price, cost_price, active FROM products ORDER BY legacy_id",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(
        products[0],
        (
            "Test hinge".into(),
            Some("1001".into()),
            1_500,
            Some(1_350),
            Some(1_235),
            true
        )
    );
    assert_eq!(products[2].1, None);
    assert!(!products[2].5, "status 0 → inactive");
    let pack: i32 = sqlx::query_scalar("SELECT factor FROM product_units")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(pack, 12);
    let stock: Vec<i64> =
        sqlx::query_scalar("SELECT quantity FROM stock_balances ORDER BY quantity")
            .fetch_all(&db)
            .await
            .unwrap();
    assert_eq!(stock, [7, 120]);

    let mut tx = retailos_server::db::begin_tenant(&db, tenant)
        .await
        .unwrap();
    let opening = balance(&mut tx, tenant, Account::OpeningEquity)
        .await
        .unwrap();
    // Customers owe 12,500.50 − 300 advance; the shop owes the supplier 80,000.
    assert_eq!(opening, -(1_250_050 - 30_000) + 8_000_000);
    assert_eq!(balance(&mut tx, tenant, Account::Sales).await.unwrap(), 0);
    assert_eq!(balance_mismatches(&mut tx).await.unwrap(), 0);
    tx.commit().await.unwrap();

    // Same export again: nothing new.
    let again = import_candela(&db, "candela-shop", &dir, true)
        .await
        .unwrap();
    assert!(again.committed);
    assert_eq!(again.applied, 0, "{again:#?}");
    let customers: i64 = sqlx::query_scalar("SELECT count(*) FROM customers")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(customers, 3);
}

#[sqlx::test(migrations = "./migrations")]
async fn corrected_export_updates_instead_of_duplicating(db: PgPool) {
    tenant(&db).await;
    let first = export_dir(&[("tblMemberInfo.csv", MEMBERS)]);
    assert!(
        import_candela(&db, "candela-shop", &first, true)
            .await
            .unwrap()
            .committed
    );
    let corrected = export_dir(&[(
        "tblMemberInfo.csv",
        &MEMBERS.replace("Ayesha Test", "Ayesha Corrected"),
    )]);
    assert!(
        import_candela(&db, "candela-shop", &corrected, true)
            .await
            .unwrap()
            .committed
    );
    let names: Vec<String> = sqlx::query_scalar("SELECT name FROM customers ORDER BY code")
        .fetch_all(&db)
        .await
        .unwrap();
    assert_eq!(names, ["Raza, Test", "Ayesha Corrected", "Bilal Test"]);
}

#[sqlx::test(migrations = "./migrations")]
async fn bad_rows_block_the_commit(db: PgPool) {
    tenant(&db).await;
    let dir = export_dir(&[
        ("customer_balances.csv", "member_no,balance\nNOPE,100\n"),
        ("tblMemberInfo.csv", MEMBERS),
    ]);
    let report = import_candela(&db, "candela-shop", &dir, true)
        .await
        .unwrap();
    assert!(!report.committed);
    let customers: i64 = sqlx::query_scalar("SELECT count(*) FROM customers")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(customers, 0);
    let empty = export_dir(&[]);
    assert!(
        import_candela(&db, "candela-shop", &empty, false)
            .await
            .is_err()
    );
}
