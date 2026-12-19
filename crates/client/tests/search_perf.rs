//! Customer search must stay under 100 ms with 100k customers
//! (docs/PERFORMANCE.md).
#![allow(clippy::unwrap_used)]

use std::time::{Duration, Instant};

use retailos_client::Store;
use retailos_core::sync::CustomerData;
use uuid::Uuid;

#[test]
fn search_100k_customers() {
    let mut store = Store::open_in_memory().unwrap();
    let names = [
        "Ali", "Ahmed", "Bilal", "Fatima", "Usman", "Ayesha", "Hamza", "Zainab",
    ];
    let areas = ["Saddar", "Gulberg", "Model Town", "Johar", "Clifton"];
    let customers: Vec<CustomerData> = (0..100_000)
        .map(|i| CustomerData {
            id: Uuid::now_v7(),
            name: format!("{} {}", names[i % names.len()], i),
            phone: Some(format!("03{:09}", i)),
            cnic: None,
            address: None,
            area: Some(areas[i % areas.len()].to_owned()),
            assigned_agent_id: None,
            ..CustomerData::default()
        })
        .collect();
    store.import_customers(&customers).unwrap();

    // Warm up, then take the slowest of several queries.
    store.search_customers("ali", 50).unwrap();
    let mut slowest = Duration::ZERO;
    for query in ["ali 4242", "03000099", "fatima gulberg", "zain", "usman 9"] {
        let started = Instant::now();
        let rows = store.search_customers(query, 50).unwrap();
        slowest = slowest.max(started.elapsed());
        assert!(!rows.is_empty(), "no results for {query}");
    }
    println!("slowest search over 100k customers: {slowest:?}");
    assert!(
        slowest < Duration::from_millis(100),
        "search took {slowest:?}"
    );
}
