//! Candela import straight from the native export tables (column names from
//! the shop's `00_all_columns.csv`), and the read-only archive of old
//! bills. Made-up rows only.
#![allow(clippy::unwrap_used)]

mod common;

use std::path::PathBuf;

use axum::http::{Method, StatusCode};
use common::*;
use retailos_core::ledger::Account;
use retailos_server::candela::import_candela;
use retailos_server::ledger::{balance, balance_mismatches};
use sqlx::PgPool;
use uuid::Uuid;

fn export_dir(files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("candela-native-{}", Uuid::now_v7()));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, text) in files {
        std::fs::write(dir.join(name), text).unwrap();
    }
    dir
}

const AREAS: &str = "city_area_id,city_id,field_name,field_code\n9,1,Satellite Town,ST\n";
const MEMBERS: &str =
    "member_id,shop_id,member_no,member_name,phone_Mobile,City_Area_ID,allow_credit
101,1,1,Hamid Test,0300-1112233,9,1
102,1,2,Sana Test,0301-2223344,,1
";
const SUPPLIERS: &str =
    "supplier_id,field_name,Company_Name,mobile\n7,x,Test Traders,0321-5556667\n";
const CATEGORIES: &str =
    "category_id,line_item_id,field_name,field_code\n3,1,Hardware,HW\n4,1,Paint,PT\n";
const PRODUCTS: &str = "product_id,line_item_id,item_name,category_id,Average_cost,Product_code,status,number_of_pieces
501,1,Test hinge,3,10.0000,1001,1,12
502,1,Test paint,4,,2001,1,1
";
const ITEMS: &str =
    "Product_Item_ID,Product_ID,Size_ID,Avg_Cost_Price,CustomerSKUCode,CustomerSKUCode2
9501,501,0,10.0000,8960000001001,
9502,502,0,800.0000,,
";
// Hinge: an old price, the current one, and a future one. Paint: an ended
// price and a current one; the shop price wins over both.
const PRICES: &str = "product_price_id,product_price,start_date,end_date,readonly,product_item_id
1,12.0000,2019-01-01 00:00:00.000,,,9501
2,15.0000,2024-06-01 00:00:00.000,,,9501
3,99.0000,2999-01-01 00:00:00.000,,,9501
4,900.0000,2018-01-01 00:00:00.000,2019-01-01 00:00:00.000,,9502
5,950.0000,2/1/2020 9:00:00 AM,,,9502
";
const SHOP_PRICES: &str =
    "Shop_product_price_id,Shop_id,Item_id,Price,Last_updated\n1,1,9502,975.5000,2024-01-01\n";
const INVENTORY: &str = "shop_inventory_id,shop_id,quantity,Product_Item_ID,closing_inv,TimeStamp
1,1,120.000,9501,0,2026-12-01
2,1,7.000,9502,0,2026-12-01
";
const RECEIVABLES: &str = "Insert_Type,Total_Sale,Total_Receipt,Total_Payment,Current_Balance,Customer_id,Date_Balance,Customer_Name,shop_id
C,50000.0000,37500.0000,0.0000,12500.0000,101,0,Hamid Test,1
C,1000.0000,1300.0000,0.0000,-300.0000,102,0,Sana Test,1
";
const SUPPLIER_CLOSING: &str =
    "closing_id,supplier_id,closing_date,closing_balance,comments,user_id
1,7,2025-01-01 00:00:00,50000.0000,,1
2,7,2026-11-30 00:00:00,80000.0000,,1
";
const SALES: &str = "sale_id,shop_id,member_id,sale_date,invoice_no,GT_amount,Mark_Discount,NT_amount,Cust_name,Cash_amt,Card_amt,CreditAmount,MobileNumber,IsVoided
1,1,101,2024-05-10 13:45:00.000,5001,300.0000,10.0000,290.0000,,90.0000,0,200.0000,,0
2,1,0,2024-05-11 10:00:00.000,5002,30.0000,0,30.0000,Walk-in Ali,30.0000,0,0,0300 7778889,0
3,1,0,2120-01-01 00:00:00.000,5003,10.0000,0,10.0000,Typo date,10,0,0,,0
";
const LINES: &str = "sale_line_item_id,shop_id,sale_id,Unit_price,product_discount_amount,mem_discount_amount,qty,is_return_item,Product_Item_ID,Product_code
1,1,1,15.0000,0,0,12.000,0,9501,1001
2,1,1,150.0000,10.0000,0,1.000,0,,OLD-1
3,1,2,15.0000,0,0,2.000,0,9501,1001
4,1,3,10.0000,0,0,1,0,9501,1001
";

fn full_export() -> PathBuf {
    export_dir(&[
        ("tblDefCityAreas.csv", AREAS),
        ("tblMemberInfo.csv", MEMBERS),
        ("tblDefSuppliers.csv", SUPPLIERS),
        ("tblDefCategory.csv", CATEGORIES),
        ("tblDefProducts.csv", PRODUCTS),
        ("tblProductItem.csv", ITEMS),
        ("tblDefProductPrice.csv", PRICES),
        ("tblDefProductPriceShopBased.csv", SHOP_PRICES),
        ("tblShopProductInventory.csv", INVENTORY),
        ("tblCustomerReceiveable.csv", RECEIVABLES),
        ("tblSupplierClosingBalance.csv", SUPPLIER_CLOSING),
        ("tblSales.csv", SALES),
        ("tblSalesLineItems.csv", LINES),
    ])
}

#[sqlx::test(migrations = "./migrations")]
async fn native_tables_import_and_old_bills_are_viewable(db: PgPool) {
    let s = shop(&db, "shop-a").await;
    let dir = full_export();

    let dry = import_candela(&db, "shop-a", &dir, false).await.unwrap();
    assert!(!dry.committed);
    assert_eq!(dry.customers_owed, 1_250_000);
    assert_eq!(dry.customer_advances, 30_000);
    assert_eq!(dry.suppliers_owed, 8_000_000); // latest closing only
    assert_eq!(dry.old_bills, 2, "the year-2120 bill is left out");
    assert_eq!(dry.old_bill_lines, 3);
    let warnings = dry.warnings.join("\n");
    assert!(
        warnings.contains("1 old bills have impossible"),
        "{warnings}"
    );
    assert!(warnings.contains("tblSupplierClosingBalance"), "{warnings}");
    assert!(
        dry.files.iter().all(|f| f.skipped.is_empty()),
        "{:#?}",
        dry.files
    );

    let done = import_candela(&db, "shop-a", &dir, true).await.unwrap();
    assert!(done.committed, "{done:#?}");
    assert_eq!(done.old_bills_added, 2);

    let products: Vec<(String, Option<String>, i64, Option<i64>)> = sqlx::query_as(
        "SELECT name, category, retail_price, cost_price FROM products ORDER BY sku",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(
        products,
        [
            (
                "Test hinge".into(),
                Some("Hardware".into()),
                1_500,
                Some(1_000)
            ),
            // Shop price wins; cost from the item when the product has none.
            (
                "Test paint".into(),
                Some("Paint".into()),
                97_550,
                Some(80_000)
            ),
        ]
    );
    let barcodes: Vec<String> =
        sqlx::query_scalar("SELECT barcode FROM product_barcodes ORDER BY barcode")
            .fetch_all(&db)
            .await
            .unwrap();
    assert_eq!(barcodes, ["1001", "2001", "8960000001001"]);
    let stock: Vec<i64> =
        sqlx::query_scalar("SELECT quantity FROM stock_balances ORDER BY quantity")
            .fetch_all(&db)
            .await
            .unwrap();
    assert_eq!(stock, [7, 120]);
    let area: Option<String> =
        sqlx::query_scalar("SELECT area FROM customers WHERE legacy_id = '101'")
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(area.as_deref(), Some("Satellite Town"));

    let mut tx = retailos_server::db::begin_tenant(&db, s.tenant)
        .await
        .unwrap();
    let opening = balance(&mut tx, s.tenant, Account::OpeningEquity)
        .await
        .unwrap();
    assert_eq!(opening, -(1_250_000 - 30_000) + 8_000_000);
    // Old bills never touch the ledger.
    assert_eq!(balance(&mut tx, s.tenant, Account::Sales).await.unwrap(), 0);
    assert_eq!(balance_mismatches(&mut tx).await.unwrap(), 0);
    tx.commit().await.unwrap();

    // Importing again changes nothing and adds no old bills.
    let again = import_candela(&db, "shop-a", &dir, true).await.unwrap();
    assert!(again.committed);
    assert_eq!(again.applied, 0, "{again:#?}");
    assert_eq!(again.old_bills_added, 0);

    // The archive cannot be edited.
    let err = sqlx::query("UPDATE legacy_sales SET net = 0")
        .execute(&db)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("append-only"), "{err}");

    // Staff see old bills; the customer sees their own.
    let (app, _) = router(db.clone());
    let cashier = login(&app, "shop-a", CASHIER_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let agent = login(&app, "shop-a", AGENT_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let (status, all) = call(&app, Method::GET, "/v1/history/sales", Some(&cashier), None).await;
    assert_eq!(status, StatusCode::OK, "{all}");
    assert_eq!(all.as_array().unwrap().len(), 2);
    assert_eq!(all[0]["walk_in_name"], "Walk-in Ali");
    assert_eq!(all[1]["customer_name"], "Hamid Test");
    assert_eq!(all[1]["credit"], 20_000);
    assert_eq!(all[1]["lines"][0]["quantity_milli"], 12_000);
    assert_eq!(all[1]["lines"][0]["amount"], 18_000);
    assert_eq!(all[1]["lines"][1]["description"], "OLD-1");
    assert_eq!(all[1]["lines"][1]["amount"], 14_000);
    let (_, found) = call(
        &app,
        Method::GET,
        "/v1/history/sales?q=7778889",
        Some(&cashier),
        None,
    )
    .await;
    assert_eq!(found.as_array().unwrap().len(), 1);
    let (_, by_date) = call(
        &app,
        Method::GET,
        "/v1/history/sales?from=2024-05-11&to=2024-05-11",
        Some(&cashier),
        None,
    )
    .await;
    assert_eq!(by_date.as_array().unwrap().len(), 1);
    for bad in [
        "/v1/history/sales?from=2024-06-01&to=2024-01-01",
        "/v1/history/sales?from=nope",
    ] {
        let (status, _) = call(&app, Method::GET, bad, Some(&cashier), None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
    }
    let (status, _) = call(&app, Method::GET, "/v1/history/sales", Some(&agent), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let hamid: Uuid = sqlx::query_scalar("SELECT id FROM customers WHERE legacy_id = '101'")
        .fetch_one(&db)
        .await
        .unwrap();
    let (_, his) = call(
        &app,
        Method::GET,
        &format!("/v1/customers/{hamid}/history"),
        Some(&cashier),
        None,
    )
    .await;
    assert_eq!(his.as_array().unwrap().len(), 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn two_shops_import_the_same_export_separately(db: PgPool) {
    let a = shop(&db, "shop-a").await;
    let b = shop(&db, "shop-b").await;
    let dir = full_export();
    assert!(
        import_candela(&db, "shop-a", &dir, true)
            .await
            .unwrap()
            .committed
    );
    let second = import_candela(&db, "shop-b", &dir, true).await.unwrap();
    assert!(second.committed, "{second:#?}");
    assert_eq!(second.old_bills_added, 2);
    for tenant in [a.tenant, b.tenant] {
        let (customers, bills): (i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM customers WHERE tenant_id = $1),
                    (SELECT count(*) FROM legacy_sales WHERE tenant_id = $1)",
        )
        .bind(tenant)
        .fetch_one(&db)
        .await
        .unwrap();
        assert_eq!((customers, bills), (2, 2));
    }
    // Shop B's staff never see shop A's old bills.
    let (app, _) = router(db.clone());
    let owner_b = login(&app, "shop-b", OWNER_PHONE, Uuid::now_v7())
        .await
        .access_token;
    let a_customer: Uuid =
        sqlx::query_scalar("SELECT id FROM customers WHERE tenant_id = $1 LIMIT 1")
            .bind(a.tenant)
            .fetch_one(&db)
            .await
            .unwrap();
    let (_, seen) = call(
        &app,
        Method::GET,
        &format!("/v1/customers/{a_customer}/history"),
        Some(&owner_b),
        None,
    )
    .await;
    assert!(seen.as_array().unwrap().is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn doubtful_balances_block_the_commit(db: PgPool) {
    shop(&db, "shop-a").await;
    let dir = export_dir(&[
        ("tblMemberInfo.csv", MEMBERS),
        (
            "tblCustomerReceiveable.csv",
            "Total_Sale,Total_Receipt,Total_Payment,Current_Balance,Customer_id
100,0,0,100,101
100,0,0,100,101
",
        ),
    ]);
    let report = import_candela(&db, "shop-a", &dir, true).await.unwrap();
    assert!(!report.committed);
    let skipped = report
        .files
        .iter()
        .flat_map(|f| f.skipped.clone())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(skipped.contains("listed twice"), "{skipped}");
    // A balance that does not add up is flagged for the owner.
    let dir = export_dir(&[
        ("tblMemberInfo.csv", MEMBERS),
        (
            "tblCustomerReceiveable.csv",
            "Total_Sale,Total_Receipt,Total_Payment,Current_Balance,Customer_id\n100,0,0,90,101\n",
        ),
    ]);
    let dry = import_candela(&db, "shop-a", &dir, false).await.unwrap();
    assert!(
        dry.warnings
            .join("\n")
            .contains("is not sales − receipts + payments")
    );
}
