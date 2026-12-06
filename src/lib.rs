//! LGPD vendor register for Laravel for Rust: the third parties you share personal data with,
//! their data processing agreements (DPA), international transfers (art. 33), periodic reviews
//! and offboarding (art. 16). Each [`Vendor`] tells you what it still owes with
//! [`Vendor::issues`].

use std::collections::BTreeMap;

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::db::Json;
use laravel::foundation::ServiceProvider;
use laravel::model::{model, update};
use laravel::prelude::*;
use laravel::time::{Dates, Timestamp, ToSpan, civil::Date};
use serde::{Deserialize, Serialize};

/// Package config. `LGPD_VENDORS_HOME_COUNTRY` overrides `home_country`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VendorsConfig {
    /// DPA checklist: `(key, what the agreement must cover)`.
    pub dpa_checklist: Vec<(String, String)>,
    /// Months between reviews, per risk tier.
    pub review_months: BTreeMap<VendorRisk, i64>,
    /// ISO 3166-1 alpha-2. Vendors elsewhere need a transfer mechanism.
    pub home_country: String,
}

impl Default for VendorsConfig {
    fn default() -> Self {
        let checklist = [
            (
                "instructions",
                "Processes personal data only on the controller's documented instructions (art. 39)",
            ),
            (
                "confidentiality",
                "People who handle the data are bound to confidentiality",
            ),
            (
                "security_measures",
                "Technical and administrative security measures (art. 46)",
            ),
            (
                "sub_processors",
                "Sub-processors only with prior authorization and the same obligations",
            ),
            (
                "data_subject_rights",
                "Assists the controller with data subject requests (art. 18)",
            ),
            (
                "incident_notification",
                "Notifies the controller of security incidents without delay (art. 48)",
            ),
            (
                "international_transfers",
                "International transfers only under an art. 33 mechanism",
            ),
            (
                "deletion_on_termination",
                "Deletes or returns the data when the contract ends (art. 16)",
            ),
            (
                "audits",
                "Allows audits and provides the information needed to prove compliance",
            ),
        ];
        Self {
            dpa_checklist: checklist
                .iter()
                .map(|(key, text)| ((*key).to_owned(), (*text).to_owned()))
                .collect(),
            review_months: BTreeMap::from([
                (VendorRisk::Low, 36),
                (VendorRisk::Medium, 24),
                (VendorRisk::High, 12),
            ]),
            home_country: "BR".to_owned(),
        }
    }
}

fn settings() -> VendorsConfig {
    laravel::config::config().section::<VendorsConfig>().clone()
}

/// Processor (operador), independent controller, or joint controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum VendorRole {
    /// Processes on your behalf (art. 5, VII). Needs a DPA.
    Processor,
    /// Decides on its own purposes (art. 5, VI). No DPA.
    Controller,
    /// Decides purposes together with you. Needs an arrangement.
    JointController,
}

impl VendorRole {
    #[must_use]
    pub fn needs_agreement(self) -> bool {
        self != Self::Controller
    }
}

/// Sets how often the vendor is reviewed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum VendorRisk {
    Low,
    Medium,
    High,
}

/// Grounds for an international transfer (art. 33; Res. CD/ANPD 19/2024 for the clauses).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TransferMechanism {
    Adequacy,
    SpecificClauses,
    StandardClauses,
    BindingCorporateRules,
    SealsCertificates,
    InternationalCooperation,
    LifeProtection,
    AnpdAuthorization,
    InternationalCommitment,
    PublicPolicy,
    SpecificConsent,
    LegalBasis,
}

/// A gap to fix.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VendorIssue {
    AgreementMissing,
    AgreementExpired,
    AgreementIncomplete,
    TransferMechanismMissing,
    ReviewDue,
    DataReturnPending,
}

impl VendorIssue {
    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::AgreementMissing => "No signed data processing agreement",
            Self::AgreementExpired => "The data processing agreement has expired",
            Self::AgreementIncomplete => "The data processing agreement misses checklist items",
            Self::TransferMechanismMissing => {
                "Abroad without an international transfer mechanism (art. 33)"
            }
            Self::ReviewDue => "Periodic review is due",
            Self::DataReturnPending => {
                "Relationship ended, data deletion or return not confirmed (art. 16)"
            }
        }
    }
}

/// A third party you share personal data with.
#[model(table = "lgpd_vendors")]
pub struct Vendor {
    pub id: i64,
    pub name: String,
    /// CNPJ or foreign registration.
    pub document: Option<String>,
    pub role: VendorRole,
    pub services: Option<String>,
    pub data_categories: Option<Json<Vec<String>>>,
    /// ISO 3166-1 alpha-2.
    #[default]
    pub country: String,
    pub transfer_mechanism: Option<TransferMechanism>,
    #[default]
    pub risk: VendorRisk,
    pub dpa_signed_at: Option<Date>,
    pub dpa_expires_at: Option<Date>,
    /// Checklist key => ticked.
    pub dpa_checklist: Option<Json<BTreeMap<String, bool>>>,
    pub contact: Option<String>,
    pub reviewed_at: Option<Timestamp>,
    pub terminated_at: Option<Timestamp>,
    pub data_returned_at: Option<Timestamp>,
    pub notes: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Vendor {
    /// Gaps to fix. An ended relationship only owes the confirmation that the data was deleted
    /// or returned.
    #[must_use]
    pub fn issues(&self) -> Vec<VendorIssue> {
        if self.terminated_at.is_some() {
            return if self.data_returned_at.is_none() {
                vec![VendorIssue::DataReturnPending]
            } else {
                vec![]
            };
        }
        let mut issues = vec![];
        if self.role.needs_agreement() {
            match (self.dpa_signed_at, self.dpa_expires_at) {
                (None, _) => issues.push(VendorIssue::AgreementMissing),
                (Some(_), Some(expires)) if expires < laravel::time::today() => {
                    issues.push(VendorIssue::AgreementExpired);
                }
                _ => {}
            }
            if self.dpa_signed_at.is_some() && !self.missing_checklist_items().is_empty() {
                issues.push(VendorIssue::AgreementIncomplete);
            }
        }
        if self.is_abroad() && self.transfer_mechanism.is_none() {
            issues.push(VendorIssue::TransferMechanismMissing);
        }
        if self.next_review_at().is_past() {
            issues.push(VendorIssue::ReviewDue);
        }
        issues
    }

    /// Checklist keys not ticked yet.
    #[must_use]
    pub fn missing_checklist_items(&self) -> Vec<String> {
        let ticked = self.dpa_checklist.as_ref().map(|json| &json.0);
        settings()
            .dpa_checklist
            .into_iter()
            .map(|(key, _)| key)
            .filter(|key| ticked.and_then(|map| map.get(key)) != Some(&true))
            .collect()
    }

    #[must_use]
    pub fn is_abroad(&self) -> bool {
        !self.country.eq_ignore_ascii_case(&settings().home_country)
    }

    /// Last review (or creation) plus the risk tier's interval.
    #[must_use]
    pub fn next_review_at(&self) -> Timestamp {
        let months = settings()
            .review_months
            .get(&self.risk)
            .copied()
            .unwrap_or(12);
        self.reviewed_at
            .unwrap_or(self.created_at)
            .plus(months.months())
    }

    /// Active (not terminated) vendors, by name.
    ///
    /// # Errors
    ///
    /// When the query fails.
    pub async fn active() -> laravel::Result<Vec<Self>> {
        Self::query()
            .filter(Self::terminated_at.is_null())
            .order_by(Self::name.asc())
            .get()
            .await
    }

    /// # Errors
    ///
    /// When the update fails.
    pub async fn mark_reviewed(&mut self) -> laravel::Result<()> {
        let this = self;
        update!(this {
            reviewed_at: laravel::now()
        })
        .await?;
        Ok(())
    }

    /// The contract ended.
    ///
    /// # Errors
    ///
    /// When the update fails.
    pub async fn terminate(&mut self) -> laravel::Result<()> {
        let this = self;
        update!(this {
            terminated_at: laravel::now()
        })
        .await?;
        Ok(())
    }

    /// # Errors
    ///
    /// When the update fails.
    pub async fn confirm_data_returned(&mut self) -> laravel::Result<()> {
        let this = self;
        update!(this {
            data_returned_at: laravel::now()
        })
        .await?;
        Ok(())
    }
}

/// One row of the `lgpd:vendors` report.
#[derive(Debug, Clone, Serialize)]
pub struct ReportRow {
    pub id: i64,
    pub name: String,
    pub role: VendorRole,
    pub country: String,
    pub risk: VendorRisk,
    pub next_review: Option<String>,
    pub issues: Vec<VendorIssue>,
}

/// Every vendor (or only those with issues), by name.
///
/// # Errors
///
/// When the query fails.
pub async fn report(only_issues: bool) -> laravel::Result<Vec<ReportRow>> {
    let vendors = Vendor::query().order_by(Vendor::name.asc()).get().await?;
    Ok(vendors
        .into_iter()
        .map(|vendor| ReportRow {
            next_review: vendor
                .terminated_at
                .is_none()
                .then(|| vendor.next_review_at().strftime("%Y-%m-%d").to_string()),
            issues: vendor.issues(),
            id: vendor.id,
            name: vendor.name,
            role: vendor.role,
            country: vendor.country,
            risk: vendor.risk,
        })
        .filter(|row| !only_issues || !row.issues.is_empty())
        .collect())
}

/// Registers the migration and `lgpd:vendors`. Pass a [`VendorsConfig`] to change the checklist
/// or review intervals.
#[derive(Default)]
pub struct LgpdVendorsServiceProvider(pub VendorsConfig);

impl ServiceProvider for LgpdVendorsServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        let mut settings = self.0.clone();
        if let Some(country) = env
            .get::<String>("LGPD_VENDORS_HOME_COUNTRY")
            .filter(|c| !c.is_empty())
        {
            settings.home_country = country;
        }
        config.set(settings);
    }

    fn register(&self, app: &mut Registrar) {
        app.migrations().add(migrations());
        app.commands().add::<VendorsCommand>();
    }
}

/// `lgpd:vendors [--json] [--issues]`.
#[derive(clap::Parser)]
#[command(
    name = "lgpd:vendors",
    about = "List the vendors you share personal data with and what each one still owes"
)]
pub struct VendorsCommand {
    /// Output as JSON.
    #[arg(long)]
    json: bool,
    /// Only vendors with issues.
    #[arg(long)]
    issues: bool,
}

#[laravel::console::command]
impl VendorsCommand {
    async fn handle(self) -> laravel::Result<()> {
        let rows = report(self.issues).await?;
        if self.json {
            println!("{}", serde_json::to_string_pretty(&rows)?);
            return Ok(());
        }
        if rows.is_empty() {
            println!("No vendors to show.");
            return Ok(());
        }
        let mut with_issues = 0;
        for row in &rows {
            println!(
                "#{} {} ({:?}, {}, {:?} risk) next review: {}",
                row.id,
                row.name,
                row.role,
                row.country,
                row.risk,
                row.next_review.as_deref().unwrap_or("-"),
            );
            for issue in &row.issues {
                println!("    - {}", issue.description());
            }
            with_issues += usize::from(!row.issues.is_empty());
        }
        if with_issues > 0 {
            println!("{with_issues} vendor(s) with issues.");
        }
        Ok(())
    }
}

laravel::db::migrations!(fn migrations = "database/migrations");
