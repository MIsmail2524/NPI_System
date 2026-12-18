# Performance targets

| Operation | Target | Measured on |
|---|---|---|
| Create bill (local commit + receipt queued) | < 200 ms | Core i3, 8 GB RAM, SSD |
| Customer search (name/phone/CNIC), 100k customers | < 100 ms | same |
| Sync 1,000 changes (push or pull) | < 3 s | 4G connection |
| Cold start desktop app | < 3 s | same |
| Recovery app cold start | < 2.5 s | Android 8+, 3 GB RAM |
| API p95 latency (excluding network) | < 50 ms | 2 vCPU VPS |
| Order → shop desktop / WhatsApp | < 3 s / < 10 s | production |

Benchmarks live with the code (`cargo bench`, scripted UI timings) and run in CI on every PR that touches the relevant module.
