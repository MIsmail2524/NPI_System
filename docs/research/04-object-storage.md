# Research 04 — Low-cost object storage for photos

Date: 2026-12-20. Need: visit photos from the recovery app (compressed on the phone to about 100–200 KB), product images, and CNIC scans in a separate private bucket. The code uses the S3 API, so any S3-compatible provider works and can be changed later.

## Estimate
20 visits/day per agent × 5 agents × 150 KB ≈ 15 MB/day ≈ 5.5 GB/year. Product images: 6,269 × 100 KB ≈ 0.6 GB. One shop stays under 10 GB for the first year.

## Options (check current prices before signing up; providers change them)
| Provider | Free / cheap tier | Download (egress) | Notes |
|---|---|---|---|
| **Cloudflare R2** | about 10 GB storage free per month, then low per-GB price | **No egress fees** | S3-compatible, private buckets, presigned URLs. Recommended. |
| Backblaze B2 | about 10 GB free, then low per-TB price | Free up to a multiple of stored data | S3-compatible; good second choice. |
| Self-hosted SeaweedFS on the API server | Disk only | Server bandwidth | Already used in development (`docker-compose.yml`); fine at first, but backups become our job. |

## Recommendation
Start with **Cloudflare R2**: likely free for the first shop, no download charges when agents and the owner view photos, and the same code works with Backblaze or self-hosting later. Two buckets: `retailos-media` (visit photos, product images) and `retailos-private` (CNIC scans, encrypted, short-lived signed URLs only).

## Owner action when hosting is chosen
Create a Cloudflare account, enable R2 (asks for a payment card even on the free tier), create the two buckets and an API token limited to them. The keys go in the server's `.env`, never in git.
