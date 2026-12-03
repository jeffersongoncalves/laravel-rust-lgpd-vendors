use std::collections::BTreeMap;

use laravel::config::Env;
use laravel::db::Json;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use laravel_rust_lgpd_vendors::{
    LgpdVendorsServiceProvider, TransferMechanism, Vendor, VendorIssue, VendorRisk, VendorRole,
    VendorsConfig, report,
};

fn app() -> Application {
    Application::configure()
        .replace_env(Env::from_iter([
            ("APP_ENV", "testing"),
            ("DB_CONNECTION", "primary"),
            ("DATABASE_URL", "sqlite::memory:"),
        ]))
        .with_providers(|providers| {
            providers.add(LgpdVendorsServiceProvider(VendorsConfig {
                dpa_checklist: vec![
                    ("instructions".into(), "Instructions".into()),
                    ("audits".into(), "Audits".into()),
                ],
                ..VendorsConfig::default()
            }));
        })
        .refresh_database()
        .create()
}

#[tokio::test]
async fn issues_follow_the_vendor_lifecycle() {
    app()
        .scope(async || {
            let checklist = Json(BTreeMap::from([("instructions".to_owned(), true)]));
            let mut stripe = create!(Vendor {
                name: "Stripe",
                role: VendorRole::Processor,
                country: "US",
                risk: VendorRisk::High,
                dpa_signed_at: "2026-01-10".parse::<laravel::time::civil::Date>()?,
                dpa_checklist: checklist,
            })
            .await?;
            assert_eq!(stripe.missing_checklist_items(), vec!["audits"]);
            assert_eq!(
                stripe.issues(),
                vec![
                    VendorIssue::AgreementIncomplete,
                    VendorIssue::TransferMechanismMissing
                ]
            );

            let bank = create!(Vendor {
                name: "Bank",
                role: VendorRole::Controller,
                created_at: laravel::now().minus(4.years()),
            })
            .await?;
            assert_eq!(bank.risk, VendorRisk::Medium, "database default");
            assert_eq!(
                bank.issues(),
                vec![VendorIssue::ReviewDue],
                "controllers need no DPA"
            );

            let mut processor = create!(Vendor {
                name: "Acme",
                role: VendorRole::JointController,
                country: "PT",
                transfer_mechanism: TransferMechanism::StandardClauses,
            })
            .await?;
            assert_eq!(processor.issues(), vec![VendorIssue::AgreementMissing]);
            assert_eq!(report(true).await?.len(), 3);

            stripe.terminate().await?;
            assert_eq!(stripe.issues(), vec![VendorIssue::DataReturnPending]);
            stripe.confirm_data_returned().await?;
            assert!(stripe.issues().is_empty());
            assert_eq!(
                Vendor::active()
                    .await?
                    .iter()
                    .map(|v| v.name.as_str())
                    .collect::<Vec<_>>(),
                vec!["Acme", "Bank"]
            );

            processor.mark_reviewed().await?;
            assert!(processor.next_review_at() > laravel::now().plus(23.months()).timestamp());
            let rows = report(false).await?;
            assert_eq!(rows.len(), 3);
            assert!(
                rows[2].next_review.is_none(),
                "terminated vendors are not reviewed"
            );
            Ok::<(), laravel::Error>(())
        })
        .await
        .unwrap();
}
