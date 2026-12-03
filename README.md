![Laravel Rust LGPD Vendors](banners/laravel-rust-lgpd-vendors.png)

# Laravel Rust LGPD Vendors

[![Release](https://img.shields.io/github/v/release/jeffersongoncalves/laravel-rust-lgpd-vendors?style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-lgpd-vendors/releases)
[![Tests](https://img.shields.io/github/actions/workflow/status/jeffersongoncalves/laravel-rust-lgpd-vendors/tests.yml?branch=main&label=tests&style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-lgpd-vendors/actions/workflows/tests.yml)
[![License](https://img.shields.io/github/license/jeffersongoncalves/laravel-rust-lgpd-vendors?style=flat-square)](LICENSE.md)

A register of the third parties you share personal data with, for the Brazilian General Data Protection Law (LGPD, Lei 13.709/2018), for [Laravel for Rust](https://laravel.com/rust).

Rust port of [jeffersongoncalves/laravel-lgpd-vendors](https://github.com/jeffersongoncalves/laravel-lgpd-vendors).

The controller stays responsible for what its processors (*operadores*) do with the data (arts. 39 and 42). For each vendor you record:

- its **role**: processor, independent controller or joint controller;
- a **risk tier**, which sets how often the vendor must be reviewed;
- the **data processing agreement** (DPA): when it was signed and when it expires, plus a checklist of what it must cover;
- where the vendor is, and the **international transfer mechanism** (art. 33) when it is abroad;
- when the relationship **ended**, and whether the data was deleted or returned (art. 16).

Each vendor then tells you what it still owes.

> This package gives you tooling. It does not make you compliant on its own. Your agreements need legal review.

> Laravel for Rust is in beta (0.x). This crate follows it and may break with it until 1.0.

## Installation

```toml
[dependencies]
laravel-rust-lgpd-vendors = { git = "https://github.com/jeffersongoncalves/laravel-rust-lgpd-vendors" }
```

```rust
use laravel_rust_lgpd_vendors::LgpdVendorsServiceProvider;

.with_providers(|providers| {
    providers.add(LgpdVendorsServiceProvider::default());
})
```

The provider registers the `lgpd_vendors` migration and the `lgpd:vendors` command.

## Configuration

| Env | Default |
|---|---|
| `LGPD_VENDORS_HOME_COUNTRY` | `BR` |

The DPA checklist and the review intervals live in `VendorsConfig`:

```rust
use laravel_rust_lgpd_vendors::{LgpdVendorsServiceProvider, VendorsConfig};

providers.add(LgpdVendorsServiceProvider(VendorsConfig {
    dpa_checklist: vec![("instructions".into(), "Documented instructions (art. 39)".into())],
    ..VendorsConfig::default()
}));
```

The default checklist covers documented instructions, confidentiality, security measures, sub-processors, help with data subject requests, incident notification, international transfers, deletion at the end of the contract and audits. Reviews are due every 12 months for high risk, 24 for medium and 36 for low.

## Usage

```rust
use std::collections::BTreeMap;
use laravel::db::Json;
use laravel::model::create;
use laravel_rust_lgpd_vendors::{TransferMechanism, Vendor, VendorRisk, VendorRole};

let mut stripe = create!(Vendor {
    name: "Stripe",
    role: VendorRole::Processor,
    services: "Card payments",
    data_categories: Json(vec!["name".to_owned(), "email".to_owned()]),
    country: "US",
    transfer_mechanism: TransferMechanism::StandardClauses,
    risk: VendorRisk::High,
    dpa_signed_at: "2026-01-10".parse::<laravel::time::civil::Date>()?,
    dpa_checklist: Json(BTreeMap::from([("instructions".to_owned(), true)])),
})
.await?;

stripe.issues();                  // [VendorIssue::AgreementIncomplete, ...]
stripe.missing_checklist_items(); // ["confidentiality", "security_measures", ...]
stripe.next_review_at();          // reviewed_at (or created_at) + interval for its risk
stripe.mark_reviewed().await?;

stripe.terminate().await?;        // contract ended
stripe.confirm_data_returned().await?;

Vendor::active().await?;          // not terminated, by name
```

### Issues

| Issue | When |
|---|---|
| `agreement_missing` | a processor or joint controller has no signed DPA |
| `agreement_expired` | `dpa_expires_at` has passed |
| `agreement_incomplete` | the DPA misses a checklist item |
| `transfer_mechanism_missing` | `country` is not your home country and there is no `transfer_mechanism` |
| `review_due` | the last review is older than the interval for its risk tier |
| `data_return_pending` | the vendor was terminated and the data deletion or return is not confirmed |

An independent controller (a tax authority, a bank that receives a payment) needs no DPA. After `terminate()`, only `data_return_pending` applies. `VendorIssue::description()` gives the text.

### Transfer mechanisms

`TransferMechanism` mirrors art. 33: `adequacy`, `specific_clauses`, `standard_clauses` (Res. CD/ANPD 19/2024), `binding_corporate_rules`, `seals_certificates`, `international_cooperation`, `life_protection`, `anpd_authorization`, `international_commitment`, `public_policy`, `specific_consent` and `legal_basis`.

## Report

```bash
cargo run -- lgpd:vendors             # every vendor, its next review and its issues
cargo run -- lgpd:vendors --issues    # only those with issues
cargo run -- lgpd:vendors --json
```

`report(only_issues)` returns the same rows in code.

Differences from the PHP package: the table name is fixed (`lgpd_vendors`), and the checklist and review intervals are set in code instead of a config file.

## Testing

```bash
cargo test
```

## License

The MIT License (MIT). See [LICENSE](LICENSE.md).
