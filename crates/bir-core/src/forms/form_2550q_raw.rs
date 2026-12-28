//! The texts a person typed into a 2550Q, kept beside the typed values.
//!
//! This is the list of the return's boxes and repeated rows, the names its rows
//! carry, the check that every kept text belongs to a box or row of the return,
//! and the copy of the exact texts when a 2550Q file is imported. Typed values
//! are never formatted back into a kept text.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::form_2550q::{
    Form2550QDraft, Form2550QRawEditorState, Form2550QRawEditorStateError, Form2550QRowFamily,
    Form2550QRowIdentityError,
};
use super::row_identity::{RawValue, StableInstanceId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Form2550QMemberBinding {
    field_id: &'static str,
    reviewed_xml_prefix: Option<&'static str>,
}

impl Form2550QMemberBinding {
    pub const fn field_id(self) -> &'static str {
        self.field_id
    }

    pub const fn reviewed_xml_prefix(self) -> Option<&'static str> {
        self.reviewed_xml_prefix
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Form2550QGroupBinding {
    family: Form2550QRowFamily,
    group_id: &'static str,
    members: &'static [Form2550QMemberBinding],
    has_live_editor_controls: bool,
}

impl Form2550QGroupBinding {
    pub const fn family(self) -> Form2550QRowFamily {
        self.family
    }

    pub const fn group_id(self) -> &'static str {
        self.group_id
    }

    pub const fn members(self) -> &'static [Form2550QMemberBinding] {
        self.members
    }

    pub const fn has_live_editor_controls(self) -> bool {
        self.has_live_editor_controls
    }
}

const SCHEDULE_1_MEMBERS: [Form2550QMemberBinding; 9] = [
    member("txtDatePurchase1", Some("txtDatePurchase")),
    member("txtSourceCode1", Some("txtSourceCode")),
    member("txtDescription1", Some("txtDescription")),
    member("txtAmountPurchase1", Some("txtAmountPurchase")),
    member("txtInputTax1", Some("txtInputTax")),
    member("txtEstimatedLife1", Some("txtEstimatedLife")),
    member("txtRecognizedLife1", Some("txtRecognizedLife")),
    member("txtAllowedInputTax1", Some("txtAllowedInputTax")),
    member("txtBalanceInputTax1", Some("txtBalanceInputTax")),
];

const SCHEDULE_3_MEMBERS: [Form2550QMemberBinding; 5] = [
    member("txtDateCovered3", Some("txtDateCovered3")),
    member("txtDateCovered3To", Some("txtDateCovered3To")),
    member("txtNameWithHoldingAgent3", Some("txtNameWithHoldingAgent3")),
    member("txtIncomePayment3", Some("txtIncomePayment3")),
    member("txtTotalTaxWithHeld3", Some("txtTotalTaxWithHeld3")),
];

const SCHEDULE_4_MEMBERS: [Form2550QMemberBinding; 6] = [
    member("txtDate4", Some("txtDate4")),
    member("txtDate4To", Some("txtDate4To")),
    member("txtNameOfMiller4", Some("txtNameOfMiller4")),
    member("txtNameOfTaxpayer4", Some("txtNameOfTaxpayer4")),
    member(
        "txtOfficialReceiptNumber4",
        Some("txtOfficialReceiptNumber4"),
    ),
    member("txtAmountPaid4", Some("txtAmountPaid4")),
];

const ITEM_19_ADDITIONAL_MEMBERS: [Form2550QMemberBinding; 2] = [
    member("frm2550qv2024:totalTaxPayableNo19Description", None),
    member("frm2550qv2024:totalTaxPayableNo19Amount", None),
];

const ITEM_42_ADDITIONAL_MEMBERS: [Form2550QMemberBinding; 2] = [
    member("frm2550qv2024:totalTaxPayableNo42Description", None),
    member("frm2550qv2024:totalTaxPayableNo42Amount", None),
];

const ITEM_47_ADDITIONAL_MEMBERS: [Form2550QMemberBinding; 2] = [
    member("frm2550qv2024:totalTaxPayableNo47Description", None),
    member("frm2550qv2024:totalTaxPayableNo47Amount", None),
];

const ITEM_56_ADDITIONAL_MEMBERS: [Form2550QMemberBinding; 2] = [
    member("frm2550qv2024:totalTaxPayableNo56Description", None),
    member("frm2550qv2024:totalTaxPayableNo56Amount", None),
];

pub(crate) const GROUP_BINDINGS: [Form2550QGroupBinding; 7] = [
    group(
        Form2550QRowFamily::Schedule1,
        "schedule-1-capital-good-row",
        &SCHEDULE_1_MEMBERS,
        true,
    ),
    group(
        Form2550QRowFamily::Schedule3,
        "schedule-3-creditable-vat-row",
        &SCHEDULE_3_MEMBERS,
        true,
    ),
    group(
        Form2550QRowFamily::Schedule4,
        "schedule-4-advance-vat-row",
        &SCHEDULE_4_MEMBERS,
        true,
    ),
    group(
        Form2550QRowFamily::Item19Additional,
        "item-19-additional-row",
        &ITEM_19_ADDITIONAL_MEMBERS,
        true,
    ),
    group(
        Form2550QRowFamily::Item42Additional,
        "item-42-additional-row",
        &ITEM_42_ADDITIONAL_MEMBERS,
        true,
    ),
    group(
        Form2550QRowFamily::Item47Additional,
        "item-47-additional-row",
        &ITEM_47_ADDITIONAL_MEMBERS,
        true,
    ),
    group(
        Form2550QRowFamily::Item56Additional,
        "item-56-additional-row",
        &ITEM_56_ADDITIONAL_MEMBERS,
        true,
    ),
];

pub(crate) const SINGLETON_FIELD_IDS: [&str; 66] = [
    "frm2550qv2024:calendarNo1",
    "frm2550qv2024:fiscalNo1",
    "frm2550qv2024:OptQuarter1",
    "frm2550qv2024:OptQuarter2",
    "frm2550qv2024:OptQuarter3",
    "frm2550qv2024:OptQuarter4",
    "frm2550qv2024:amendedReturnYesNo5",
    "frm2550qv2024:amendedReturnNo5",
    "frm2550qv2024:OptShortPrd1",
    "frm2550qv2024:OptShortPrd2",
    "frm2550qv2024:selectedMonthNo2",
    "frm2550qv2024:txtYearNo2",
    "frm2550qv2024:RtnPeriodFromNo4",
    "frm2550qv2024:RtnPeriodToNo4",
    "frm2550qv2024:txtTIN1",
    "frm2550qv2024:txtTIN2",
    "frm2550qv2024:txtTIN3",
    "frm2550qv2024:branchCode",
    "frm2550qv2024:txtRDOCode",
    "frm2550qv2024:taxpayerName",
    "frm2550qv2024:taxpayerAddress",
    "frm2550qv2024:taxpayerZip",
    "frm2550qv2024:taxpayerContactNumber",
    "frm2550qv2024:taxpayerEmailAddress",
    "frm2550qv2024:taxPayerClassification1",
    "frm2550qv2024:taxPayerClassification2",
    "frm2550qv2024:taxPayerClassification3",
    "frm2550qv2024:taxPayerClassification4",
    "frm2550qv2024:internationalTreatyYn",
    "frm2550qv2024:specialRateYn",
    "frm2550qv2024:specifyInternationalTreaty",
    "frm2550qv2024:vatPaidReturn",
    "frm2550qv2024:addSpecifyNo19",
    "frm2550qv2024:otherCreditsNo19",
    "frm2550qv2024:surcharge",
    "frm2550qv2024:interest",
    "frm2550qv2024:compromise",
    "frm2550qv2024:vatableSales",
    "frm2550qv2024:zeroRatedSales",
    "frm2550qv2024:exemptSales",
    "frm2550qv2024:lessOutputVat",
    "frm2550qv2024:addOutputVat",
    "frm2550qv2024:inputTaxCarried",
    "frm2550qv2024:transitionalInputTax",
    "frm2550qv2024:presumptiveInputTax",
    "frm2550qv2024:addSpecifyNo42",
    "frm2550qv2024:otherSpecify42",
    "frm2550qv2024:domesticPurchase",
    "frm2550qv2024:domesticInputTax",
    "frm2550qv2024:servicesPurchase",
    "frm2550qv2024:serviceInputTax",
    "frm2550qv2024:importPurchase",
    "frm2550qv2024:importInputTax",
    "frm2550qv2024:addSpecifyNo47",
    "frm2550qv2024:otherSpecify47",
    "otherSpecify47B",
    "frm2550qv2024:domesticPurchaseNoTax",
    "frm2550qv2024:vatExemptImports",
    "frm2550qv2024:vatRefund",
    "frm2550qv2024:inputVatUnpaid",
    "frm2550qv2024:addSpecifyNo56",
    "frm2550qv2024:otherSpecify56",
    "frm2550qv2024:addInputVat",
    "frm2550qv2024:sched2InputTaxDirect",
    "frm2550qv2024:sched2VatExemptSale",
    "frm2550qv2024:sched2AmountInputTax",
];

/// Closed inventory of the 20 non-v1 local-print buffers in the current
/// editor. They are persisted losslessly in raw editor state but are
/// intentionally excluded from the rules-engine `RawInputSnapshot`.
pub(crate) const LOCAL_PRINT_RAW_FIELD_KEYS: [&str; 20] = [
    "signatory",
    "signatory_title",
    "non_individual_officer",
    "tax_agent_number",
    "tax_agent_issue",
    "tax_agent_expiry",
    "cash_amount",
    "check_bank",
    "check_number",
    "check_date",
    "check_amount",
    "tdm_number",
    "tdm_date",
    "tdm_amount",
    "other_payment_description",
    "other_payment_bank",
    "other_payment_number",
    "other_payment_date",
    "other_payment_amount",
    "machine_validation",
];

const fn member(
    field_id: &'static str,
    reviewed_xml_prefix: Option<&'static str>,
) -> Form2550QMemberBinding {
    Form2550QMemberBinding {
        field_id,
        reviewed_xml_prefix,
    }
}

const fn group(
    family: Form2550QRowFamily,
    group_id: &'static str,
    members: &'static [Form2550QMemberBinding],
    has_live_editor_controls: bool,
) -> Form2550QGroupBinding {
    Form2550QGroupBinding {
        family,
        group_id,
        members,
        has_live_editor_controls,
    }
}

pub const fn form_2550q_group_bindings() -> &'static [Form2550QGroupBinding] {
    &GROUP_BINDINGS
}

pub const fn form_2550q_singleton_field_ids() -> &'static [&'static str] {
    &SINGLETON_FIELD_IDS
}

pub const fn form_2550q_local_print_raw_field_keys() -> &'static [&'static str] {
    &LOCAL_PRINT_RAW_FIELD_KEYS
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Form2550QCaptureError {
    RowIdentity(Form2550QRowIdentityError),
    RawEditorState(Form2550QRawEditorStateError),
    AmbiguousLegacyRepeatedBinding {
        family: Form2550QRowFamily,
    },
    UnexpectedSingletonField {
        field_key: String,
    },
    UnexpectedRepeatedField {
        family: Form2550QRowFamily,
        instance_id: StableInstanceId,
        field_key: String,
    },
    OrphanRepeatedInstance {
        family: Form2550QRowFamily,
        instance_id: StableInstanceId,
    },
    InvalidMalformedPath {
        path: String,
    },
    UnknownMalformedField {
        path: String,
    },
    OrphanMalformedRepeatedInstance {
        path: String,
        family: Form2550QRowFamily,
        instance_id: StableInstanceId,
    },
    MalformedPathWithoutRawValue {
        path: String,
    },
}

impl fmt::Display for Form2550QCaptureError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RowIdentity(error) => write!(formatter, "2550Q row identity is unsafe: {error}"),
            Self::RawEditorState(error) => {
                write!(formatter, "2550Q raw editor state is unsafe: {error}")
            }
            Self::AmbiguousLegacyRepeatedBinding { family } => write!(
                formatter,
                "2550Q {} has persisted raw repeated values while at least one row lacks stable identity",
                family.label()
            ),
            Self::UnexpectedSingletonField { field_key } => write!(
                formatter,
                "2550Q raw editor state contains unbound singleton field {field_key}"
            ),
            Self::UnexpectedRepeatedField {
                family,
                instance_id,
                field_key,
            } => write!(
                formatter,
                "2550Q raw editor state contains unbound {} field {field_key} for row {instance_id}",
                family.label()
            ),
            Self::OrphanRepeatedInstance {
                family,
                instance_id,
            } => write!(
                formatter,
                "2550Q raw editor state contains orphan {} row {instance_id}",
                family.label()
            ),
            Self::InvalidMalformedPath { path } => write!(
                formatter,
                "2550Q raw editor state contains noncanonical malformed-field path {path}"
            ),
            Self::UnknownMalformedField { path } => write!(
                formatter,
                "2550Q raw editor state contains malformed-field path for unknown field {path}"
            ),
            Self::OrphanMalformedRepeatedInstance {
                path,
                family,
                instance_id,
            } => write!(
                formatter,
                "2550Q malformed-field path {path} refers to orphan {} row {instance_id}",
                family.label()
            ),
            Self::MalformedPathWithoutRawValue { path } => write!(
                formatter,
                "2550Q malformed-field path {path} has no corresponding captured raw value"
            ),
        }
    }
}

impl std::error::Error for Form2550QCaptureError {}

impl From<Form2550QRowIdentityError> for Form2550QCaptureError {
    fn from(error: Form2550QRowIdentityError) -> Self {
        Self::RowIdentity(error)
    }
}

impl From<Form2550QRawEditorStateError> for Form2550QCaptureError {
    fn from(error: Form2550QRawEditorStateError) -> Self {
        Self::RawEditorState(error)
    }
}

/// Validate the raw-state version and legacy row/raw relationship before
/// allocating any missing stable IDs, then validate the complete identity set.
///
/// If persisted repeated raw values exist for a family containing an
/// unidentified row, this fails without mutating the draft because positional
/// rebinding would be ambiguous.
pub fn prepare_form_2550q_live_row_identities(
    draft: &mut Form2550QDraft,
) -> Result<bool, Form2550QCaptureError> {
    draft.raw_editor_state.validate_version()?;
    reject_ambiguous_legacy_repeated_bindings(draft)?;
    let changed = draft.ensure_repeating_row_ids()?;
    draft.validate_repeating_row_ids()?;
    Ok(changed)
}

fn reject_ambiguous_legacy_repeated_bindings(
    draft: &Form2550QDraft,
) -> Result<(), Form2550QCaptureError> {
    for family in Form2550QRowFamily::ALL {
        let has_persisted_raw_rows = draft
            .raw_editor_state
            .repeated_fields()
            .get(&family)
            .is_some_and(|instances| !instances.is_empty());
        if has_persisted_raw_rows && family_has_missing_row_identity(draft, family) {
            return Err(Form2550QCaptureError::AmbiguousLegacyRepeatedBinding { family });
        }
    }
    Ok(())
}

fn family_has_missing_row_identity(draft: &Form2550QDraft, family: Form2550QRowFamily) -> bool {
    match family {
        Form2550QRowFamily::Schedule1 => {
            draft.schedule_1.iter().any(|row| row.instance_id.is_none())
        }
        Form2550QRowFamily::Schedule3 => {
            draft.schedule_3.iter().any(|row| row.instance_id.is_none())
        }
        Form2550QRowFamily::Schedule4 => {
            draft.schedule_4.iter().any(|row| row.instance_id.is_none())
        }
        Form2550QRowFamily::Item19Additional => draft
            .item_19_additional_rows
            .iter()
            .any(|row| row.instance_id.is_none()),
        Form2550QRowFamily::Item42Additional => draft
            .item_42_additional_rows
            .iter()
            .any(|row| row.instance_id.is_none()),
        Form2550QRowFamily::Item47Additional => draft
            .item_47_additional_rows
            .iter()
            .any(|row| row.instance_id.is_none()),
        Form2550QRowFamily::Item56Additional => draft
            .item_56_additional_rows
            .iter()
            .any(|row| row.instance_id.is_none()),
    }
}

pub(crate) fn validate_form_2550q_raw_bindings(
    draft: &Form2550QDraft,
) -> Result<(), Form2550QCaptureError> {
    reject_ambiguous_legacy_repeated_bindings(draft)?;
    let materialized = materialized_instances(draft);
    validate_raw_state_bindings_against(draft, &materialized)?;
    validate_malformed_bindings_against(draft, &materialized)
}

pub(crate) fn validate_raw_state_bindings_against(
    draft: &Form2550QDraft,
    materialized: &BTreeMap<Form2550QRowFamily, BTreeSet<StableInstanceId>>,
) -> Result<(), Form2550QCaptureError> {
    let singleton_fields = SINGLETON_FIELD_IDS
        .into_iter()
        .chain(LOCAL_PRINT_RAW_FIELD_KEYS)
        .collect::<BTreeSet<_>>();
    for field_key in draft.raw_editor_state.singleton_fields().keys() {
        if !singleton_fields.contains(field_key.as_str()) {
            return Err(Form2550QCaptureError::UnexpectedSingletonField {
                field_key: field_key.clone(),
            });
        }
    }

    for (family, instances) in draft.raw_editor_state.repeated_fields() {
        let binding = binding_for_family(*family);
        let allowed_members = binding
            .members
            .iter()
            .map(|member| member.field_id)
            .collect::<BTreeSet<_>>();
        let declared_instances = materialized
            .get(family)
            .expect("all 2550Q row families have materialized slots");
        for (instance_id, values) in instances {
            if !declared_instances.contains(instance_id) {
                return Err(Form2550QCaptureError::OrphanRepeatedInstance {
                    family: *family,
                    instance_id: instance_id.clone(),
                });
            }
            for field_key in values.keys() {
                if !allowed_members.contains(field_key.as_str()) {
                    return Err(Form2550QCaptureError::UnexpectedRepeatedField {
                        family: *family,
                        instance_id: instance_id.clone(),
                        field_key: field_key.clone(),
                    });
                }
            }
        }
    }
    Ok(())
}

pub(crate) fn validate_malformed_bindings_against(
    draft: &Form2550QDraft,
    materialized: &BTreeMap<Form2550QRowFamily, BTreeSet<StableInstanceId>>,
) -> Result<(), Form2550QCaptureError> {
    for path in draft.raw_editor_state.malformed_fields().keys() {
        if SINGLETON_FIELD_IDS.contains(&path.as_str())
            || LOCAL_PRINT_RAW_FIELD_KEYS.contains(&path.as_str())
        {
            if draft.raw_editor_state.singleton_value(path).is_none() {
                return Err(Form2550QCaptureError::MalformedPathWithoutRawValue {
                    path: path.clone(),
                });
            }
            continue;
        }

        let parts = path.split('/').collect::<Vec<_>>();
        if parts.len() != 3 {
            return Err(Form2550QCaptureError::InvalidMalformedPath { path: path.clone() });
        }
        let Some(family) = row_family_from_canonical_path(parts[0]) else {
            return Err(Form2550QCaptureError::InvalidMalformedPath { path: path.clone() });
        };
        if !is_fixed_width_row_identity(parts[1]) {
            return Err(Form2550QCaptureError::InvalidMalformedPath { path: path.clone() });
        }
        let instance_id = StableInstanceId::parse(parts[1])
            .map_err(|_| Form2550QCaptureError::InvalidMalformedPath { path: path.clone() })?;
        let binding = binding_for_family(family);
        if !binding
            .members
            .iter()
            .any(|member| member.field_id == parts[2])
        {
            return Err(Form2550QCaptureError::UnknownMalformedField { path: path.clone() });
        }
        if !materialized
            .get(&family)
            .expect("all 2550Q row families have materialized slots")
            .contains(&instance_id)
        {
            return Err(Form2550QCaptureError::OrphanMalformedRepeatedInstance {
                path: path.clone(),
                family,
                instance_id,
            });
        }
        if draft
            .raw_editor_state
            .repeated_value(family, &instance_id, parts[2])
            .is_none()
        {
            return Err(Form2550QCaptureError::MalformedPathWithoutRawValue { path: path.clone() });
        }
    }
    Ok(())
}

fn row_family_from_canonical_path(value: &str) -> Option<Form2550QRowFamily> {
    match value {
        "schedule-1" => Some(Form2550QRowFamily::Schedule1),
        "schedule-3" => Some(Form2550QRowFamily::Schedule3),
        "schedule-4" => Some(Form2550QRowFamily::Schedule4),
        "item-19-additional" => Some(Form2550QRowFamily::Item19Additional),
        "item-42-additional" => Some(Form2550QRowFamily::Item42Additional),
        "item-47-additional" => Some(Form2550QRowFamily::Item47Additional),
        "item-56-additional" => Some(Form2550QRowFamily::Item56Additional),
        _ => None,
    }
}

pub(crate) const fn canonical_path_for_row_family(family: Form2550QRowFamily) -> &'static str {
    match family {
        Form2550QRowFamily::Schedule1 => "schedule-1",
        Form2550QRowFamily::Schedule3 => "schedule-3",
        Form2550QRowFamily::Schedule4 => "schedule-4",
        Form2550QRowFamily::Item19Additional => "item-19-additional",
        Form2550QRowFamily::Item42Additional => "item-42-additional",
        Form2550QRowFamily::Item47Additional => "item-47-additional",
        Form2550QRowFamily::Item56Additional => "item-56-additional",
    }
}

pub(crate) fn is_fixed_width_row_identity(value: &str) -> bool {
    value.len() == "row-".len() + 20
        && value.starts_with("row-")
        && value["row-".len()..]
            .bytes()
            .all(|byte| byte.is_ascii_digit())
        && value["row-".len()..].bytes().any(|byte| byte != b'0')
}

pub(crate) fn materialized_instances(
    draft: &Form2550QDraft,
) -> BTreeMap<Form2550QRowFamily, BTreeSet<StableInstanceId>> {
    [
        (
            Form2550QRowFamily::Schedule1,
            draft
                .schedule_1
                .iter()
                .filter_map(|row| row.instance_id.clone())
                .collect(),
        ),
        (
            Form2550QRowFamily::Schedule3,
            draft
                .schedule_3
                .iter()
                .filter_map(|row| row.instance_id.clone())
                .collect(),
        ),
        (
            Form2550QRowFamily::Schedule4,
            draft
                .schedule_4
                .iter()
                .filter_map(|row| row.instance_id.clone())
                .collect(),
        ),
        (
            Form2550QRowFamily::Item19Additional,
            draft
                .item_19_additional_rows
                .iter()
                .filter_map(|row| row.instance_id.clone())
                .collect(),
        ),
        (
            Form2550QRowFamily::Item42Additional,
            draft
                .item_42_additional_rows
                .iter()
                .filter_map(|row| row.instance_id.clone())
                .collect(),
        ),
        (
            Form2550QRowFamily::Item47Additional,
            draft
                .item_47_additional_rows
                .iter()
                .filter_map(|row| row.instance_id.clone())
                .collect(),
        ),
        (
            Form2550QRowFamily::Item56Additional,
            draft
                .item_56_additional_rows
                .iter()
                .filter_map(|row| row.instance_id.clone())
                .collect(),
        ),
    ]
    .into_iter()
    .collect()
}

pub(crate) fn binding_for_family(family: Form2550QRowFamily) -> &'static Form2550QGroupBinding {
    GROUP_BINDINGS
        .iter()
        .find(|binding| binding.family == family)
        .expect("all 2550Q row families have an inert binding")
}

/// Seed the persisted raw-state boundary from a reviewed 160-key source map.
///
/// This is import-only glue. It copies exact source strings; it never formats
/// typed values. Additional-item groups deliberately have no reviewed XML
/// projection and therefore are not seeded.
pub(crate) fn seed_raw_editor_state_from_reviewed_fields(
    draft: &mut Form2550QDraft,
    fields: &BTreeMap<String, String>,
) -> Result<(), Form2550QCaptureError> {
    draft.raw_editor_state.validate_version()?;
    draft.ensure_repeating_row_ids()?;

    for field_key in SINGLETON_FIELD_IDS {
        if let Some(value) = fields.get(field_key) {
            draft
                .raw_editor_state
                .set_singleton(field_key, RawValue::Text(value.clone()));
        }
    }

    seed_repeated_family(
        &mut draft.raw_editor_state,
        Form2550QRowFamily::Schedule1,
        draft
            .schedule_1
            .iter()
            .map(|row| row.instance_id.clone())
            .collect(),
        &SCHEDULE_1_MEMBERS,
        fields,
        &[10, 11],
    );
    seed_repeated_family(
        &mut draft.raw_editor_state,
        Form2550QRowFamily::Schedule3,
        draft
            .schedule_3
            .iter()
            .map(|row| row.instance_id.clone())
            .collect(),
        &SCHEDULE_3_MEMBERS,
        fields,
        &[0, 1],
    );
    seed_repeated_family(
        &mut draft.raw_editor_state,
        Form2550QRowFamily::Schedule4,
        draft
            .schedule_4
            .iter()
            .map(|row| row.instance_id.clone())
            .collect(),
        &SCHEDULE_4_MEMBERS,
        fields,
        &[0, 1],
    );
    Ok(())
}

fn seed_repeated_family(
    raw_state: &mut Form2550QRawEditorState,
    family: Form2550QRowFamily,
    instance_ids: Vec<Option<StableInstanceId>>,
    members: &[Form2550QMemberBinding],
    fields: &BTreeMap<String, String>,
    suffixes: &[u8],
) {
    for (instance_id, suffix) in instance_ids.into_iter().zip(suffixes.iter().copied()) {
        let Some(instance_id) = instance_id else {
            continue;
        };
        for member in members {
            let Some(prefix) = member.reviewed_xml_prefix else {
                continue;
            };
            let xml_key = format!("{prefix}{suffix}");
            if let Some(value) = fields.get(&xml_key) {
                raw_state.set_repeated(
                    family,
                    instance_id.clone(),
                    member.field_id,
                    RawValue::Text(value.clone()),
                );
            }
        }
    }
}
